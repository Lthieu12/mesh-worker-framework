//! MWF communication channels and commands.
//!
//! This file defines the channel types used to communicate
//! with WorkerTasks.
//!
//! All worker events are transported through WorkerCommand.
//!
//! Normal commands are processed FIFO.
//!
//! Priority commands are received through a dedicated channel
//! and processed before normal commands using a LIFO policy.
//!
//! This guarantees that commands are processed by a worker in the
//! same order they are accepted by MWF.

use std::time::Duration;
use tokio::sync::mpsc::{Receiver, Sender};
use tokio::sync::oneshot;

use crate::mwf::MWF_WRK_DATA;
use crate::mwf::{MWFError, MWFPanic};
use crate::mwf_wrk::types::WorkerError;
use crate::mwf_wrk::types::{EntityID, MessageInheritanceContext, WorkerID, WorkerState};
use crate::mwf_wrk::types::{MessageData, MessageID, MessageInstanceID, WorkerMessage};
use crate::worker_registry::Registry;

pub(crate) type WorkerSenderChannel = Sender<WorkerCommandEnvelope>;
pub(crate) type WorkerReceiverChannel = Receiver<WorkerCommandEnvelope>;

pub(crate) type WorkerNormalSenderChannel = WorkerSenderChannel;
pub(crate) type WorkerNormalReceiverChannel = WorkerReceiverChannel;
pub(crate) type WorkerPrioritySenderChannel = WorkerSenderChannel;
pub(crate) type WorkerPriorityReceiverChannel = WorkerReceiverChannel;

pub(crate) enum WorkerChannel {
    Normal,
    Priority,
}

/// Command processed by a WorkerTask.
///
/// Message-flow inheritance metadata is kept separate from `WorkerMessage`
/// because it is internal execution state, not part of the callback API.
#[derive(Debug)]
pub(crate) enum WorkerCommand {
    Init { init_data: MessageData },
    Message { message: WorkerMessage, inheritance_context: MessageInheritanceContext, priority: bool, unique: bool },
    MessageAndWaitCompletion { reply_sender: oneshot::Sender<Result<(), WorkerError>>, message: WorkerMessage, inheritance_context: MessageInheritanceContext, priority: bool },
    Close { close_data: MessageData },
}

impl WorkerCommand {
    /// Return whether this command is unique.
    pub(crate) fn is_unique_message(&self) -> bool {
        match self {
            WorkerCommand::Message { unique, .. } => *unique,

            _ => false,
        }
    }

    /// Return the MessageID carried by this command.
    pub(crate) fn message_id(&self) -> Option<&MessageID> {
        match self {
            WorkerCommand::Message { message, .. } | WorkerCommand::MessageAndWaitCompletion { message, .. } => Some(&message.message_id),
            _ => None,
        }
    }
}

/// Transport envelope containing a worker command and optional batch metadata.
#[derive(Debug)]
pub(crate) struct WorkerCommandEnvelope {
    pub(crate) command: WorkerCommand,
    pub(crate) batch_info: Option<WorkerCommandBatchInfo>,
}

impl WorkerCommandEnvelope {
    /// Create an envelope for an individual command.
    pub(crate) fn single(command: WorkerCommand) -> Self {
        Self { command, batch_info: None }
    }

    /// Create an envelope for a command belonging to a batch.
    pub(crate) fn batch(command: WorkerCommand, batch_info: WorkerCommandBatchInfo) -> Self {
        debug_assert!(batch_info.is_valid());

        Self { command, batch_info: Some(batch_info) }
    }
}

/// Identifies a worker command within a batch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct WorkerCommandBatchInfo {
    /// Unique identifier shared by all commands in the batch.
    pub(crate) batch_id: MessageInstanceID,

    /// Zero-based position of this command in the batch.
    pub(crate) batch_index: usize,

    /// Total number of commands expected in the batch.
    pub(crate) batch_count: usize,
}

impl WorkerCommandBatchInfo {
    /// Create batch metadata for one command.
    pub(crate) fn new(batch_id: MessageInstanceID, batch_index: usize, batch_count: usize) -> Self {
        debug_assert!(batch_count > 0);
        debug_assert!(batch_index < batch_count);

        Self { batch_id, batch_index, batch_count }
    }

    /// Return whether the batch metadata contains valid indices.
    pub(crate) fn is_valid(&self) -> bool {
        self.batch_count > 0 && self.batch_index < self.batch_count
    }
}

/// Validate that both the sender and receiver workers are initialized.
fn validate_sender_and_receiver(worker_registry: &Registry, sender_id: &EntityID, receiver_id: &WorkerID) -> Result<(), MWFError> {
    // External senders are not managed by MWF.
    if let EntityID::Worker(sender_worker_id) = sender_id {
        let worker_state = worker_registry.get_worker_state(sender_worker_id)?;

        if worker_state != WorkerState::Initialized {
            return Err(MWFError::Worker_NotInitialized);
        }
    }

    // Messages can only be sent to initialized workers.
    let worker_state = worker_registry.get_worker_state(receiver_id)?;

    if worker_state != WorkerState::Initialized {
        return Err(MWFError::Worker_NotInitialized);
    }

    Ok(())
}

/// Retrieve the sender channel and reservation timeout associated with a worker.
///
/// The sender and receiver states are validated before the
/// channel and its configuration are returned.
pub(crate) fn get_sender_channel(sender_id: &EntityID, receiver_id: &WorkerID, channel: WorkerChannel) -> Result<(WorkerSenderChannel, u64), MWFError> {
    let mwf_data_guard = MWF_WRK_DATA.read().expect(MWFPanic::MWFWrkData_ReadLockPoisoned.message());
    let mwf_data = mwf_data_guard.as_ref().ok_or(MWFError::Framework_NotInitialized)?;

    validate_sender_and_receiver(&mwf_data.worker_registry, sender_id, receiver_id)?;

    // Retrieve the worker-specific reservation timeout.
    let worker_configuration = mwf_data.worker_registry.get_worker_configuration(receiver_id)?;
    let timeout_ms = worker_configuration.channel_reservation_timeout_ms;

    // Retrieve the communication channel associated with the receiver.
    let sender_channel = match channel {
        WorkerChannel::Normal => mwf_data.worker_registry.get_worker_normal_channel(receiver_id)?,
        WorkerChannel::Priority => mwf_data.worker_registry.get_worker_priority_channel(receiver_id)?,
    };

    Ok((sender_channel, timeout_ms))
}

/// Retrieve the sender channel and reservation timeout after validating the maximum batch capacity.
pub(crate) fn get_sender_channel_for_batch(sender_id: &EntityID, receiver_id: &WorkerID, channel: WorkerChannel, message_count: usize) -> Result<(WorkerSenderChannel, u64), MWFError> {
    // Validate the workers and retrieve their sender channel and reservation timeout.
    let (sender_channel, timeout_ms) = get_sender_channel(sender_id, receiver_id, channel)?;

    // Retrieve the maximum channel capacity.
    let channel_capacity = sender_channel.max_capacity();

    // Reject batches that exceed the maximum channel capacity.
    if message_count > channel_capacity {
        return Err(MWFError::Messages_ExceedsChannelCapacity { message_count, channel_capacity });
    }

    Ok((sender_channel, timeout_ms))
}

/// Send a worker command while synchronizing message admission with worker shutdown.
///
/// The channel capacity is reserved before acquiring MWF_WRK_DATA.
/// Worker states are checked again immediately before inserting the command.
pub(crate) async fn send_worker_command(sender_id: &EntityID, receiver_id: &WorkerID, channel: WorkerChannel, command: WorkerCommand) -> Result<(), MWFError> {
    // Validate the workers and retrieve the sender channel.
    let (sender_channel, timeout_ms) = get_sender_channel(sender_id, receiver_id, channel)?;

    // Reserve channel capacity without holding the registry lock.
    let reservation_result = tokio::time::timeout(Duration::from_millis(timeout_ms), sender_channel.reserve()).await;

    // Handle the reservation result.
    let permit = match reservation_result {
        Ok(Ok(permit)) => permit,
        Ok(Err(_)) => return Err(MWFError::Worker_ChannelClosed),
        Err(_) => {
            return Err(MWFError::Worker_ChannelReservationTimeout { worker_id: receiver_id.clone(), timeout_ms });
        }
    };

    // Revalidate worker states while synchronizing with close_worker().
    let mwf_data_guard = MWF_WRK_DATA.read().expect(MWFPanic::MWFWrkData_ReadLockPoisoned.message());
    let mwf_data = mwf_data_guard.as_ref().ok_or(MWFError::Framework_NotInitialized)?;

    validate_sender_and_receiver(&mwf_data.worker_registry, sender_id, receiver_id)?;

    // Insert the command before releasing the registry lock.
    permit.send(WorkerCommandEnvelope::single(command));

    Ok(())
}

/// Send multiple worker commands as one atomic admission operation.
///
/// All commands are inserted into the channel after reserving sufficient
/// capacity and validating worker states.
pub(crate) async fn send_worker_commands(sender_id: &EntityID, receiver_id: &WorkerID, sender_channel: WorkerSenderChannel, timeout_ms: u64, batch_id: MessageInstanceID, commands: Vec<WorkerCommand>) -> Result<(), MWFError> {
    // An empty batch does not modify the worker queue.
    if commands.is_empty() {
        return Ok(());
    }

    let message_count = commands.len();

    // Reserve channel capacity without holding the registry lock.
    let reservation_result = tokio::time::timeout(Duration::from_millis(timeout_ms), sender_channel.reserve_many(message_count)).await;

    // Handle the reservation result.
    let permits = match reservation_result {
        Ok(Ok(permits)) => permits,
        Ok(Err(_)) => return Err(MWFError::Worker_ChannelClosed),
        Err(_) => {
            return Err(MWFError::Worker_ChannelReservationTimeout { worker_id: receiver_id.clone(), timeout_ms });
        }
    };

    // Revalidate worker states while synchronizing with close_worker().
    let mwf_data_guard = MWF_WRK_DATA.read().expect(MWFPanic::MWFWrkData_ReadLockPoisoned.message());
    let mwf_data = mwf_data_guard.as_ref().ok_or(MWFError::Framework_NotInitialized)?;

    validate_sender_and_receiver(&mwf_data.worker_registry, sender_id, receiver_id)?;

    // Insert every command with its batch metadata before releasing the registry lock.
    // No await occurs during insertion.
    let batch_count = message_count;

    for (batch_index, (permit, command)) in permits.zip(commands).enumerate() {
        let batch_info = WorkerCommandBatchInfo::new(batch_id, batch_index, batch_count);

        permit.send(WorkerCommandEnvelope::batch(command, batch_info));
    }

    Ok(())
}
