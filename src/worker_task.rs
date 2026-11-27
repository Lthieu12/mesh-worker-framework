//! Tokio runtime for MWF workers.
//!
//! This file owns the Tokio task associated with a worker instance.
//!
//! After a worker is spawned:
//! - MWF owns the Senders and the JoinHandle.
//! - WorkerTask owns the worker instance and the Receivers.
//!
//! Responsibilities:
//! - Own the worker instance.
//! - Receive commands and messages sent by MWF.
//! - Execute the worker callbacks.
//! - Terminate the worker task when requested.
//! - Process all worker commands sequentially.
//!
//! Worker commands are first collected into an internal queue.
//!
//! Priority commands are inserted using a LIFO policy.
//! Normal commands are inserted using a FIFO policy.
//!
//! Commands are then executed sequentially from this queue.
//!
//! MWF never directly calls on_init(), on_message() or on_close().
//! These callbacks are executed inside the worker task because
//! the worker instance is owned by Tokio after spawn_worker().

use futures::FutureExt;
use std::collections::{HashMap, VecDeque};
use std::panic::AssertUnwindSafe;
use std::time::Instant;
use tokio::task::JoinHandle;

use crate::MWFErr;
use crate::MWFLog;
use crate::channel::{WorkerCommand, WorkerCommandEnvelope, WorkerNormalReceiverChannel, WorkerPriorityReceiverChannel};
use crate::mwf::MWFPanic;
use crate::mwf::{MWF_WRK_CLOSE_NOTIFY, MWF_WRK_DATA, MWF_WRK_INIT_NOTIFY};
use crate::mwf_log::{LogAction, LogStatus};
use crate::mwf_wrk::traits::Worker;
use crate::mwf_wrk::types::{EntityID, WorkerError, WorkerID, WorkerState};
use crate::mwf_wrk::types::{MessageInheritanceContext, MessageInstanceID, WorkerMessage};
use crate::wait_registry::{cleanup_worker_task_message_flows, is_message_flow_active_for_worker};

tokio::task_local! {
    /// Execution context of the current MWF worker task.
    static CURRENT_WORKER_CONTEXT: WorkerExecutionContext;
    /// Inheritance context of the message currently being processed.
    static CURRENT_MESSAGE_INHERITANCE_CONTEXT: MessageInheritanceContext;
}

/// Execution context associated with a worker task.
#[derive(Debug)]
pub(crate) struct WorkerExecutionContext {
    /// ID of the worker executing the current task.
    worker_id: WorkerID,

    /// ID of the entity that spawned the current worker.
    parent_id: EntityID,
}

/// Cleans up active message flows when a worker task terminates.
struct WorkerTaskCleanupGuard {
    /// ID of the worker whose message flows must be cleaned up.
    worker_id: WorkerID,
}

impl Drop for WorkerTaskCleanupGuard {
    fn drop(&mut self) {
        // Remove remaining message flows and notify their waiters.
        if let Err(error) = cleanup_worker_task_message_flows(&self.worker_id) {
            // Convert MWFError to anyhow::Error for internal error logging.
            let error = anyhow::Error::new(error);

            // Do not panic while cleaning up a terminating worker task.
            let _ = MWFErr::add_error_internal(&EntityID::Worker(self.worker_id.clone()), Some("cleanup_worker_task_message_flows".into()), &error);
        }
    }
}

/// Return the ID of the worker executing the current MWF task.
pub(crate) fn current_worker_id() -> Option<WorkerID> {
    CURRENT_WORKER_CONTEXT.try_with(|context| context.worker_id.clone()).ok()
}

/// Return the parent entity ID of the current worker.
pub(crate) fn current_parent_id() -> Option<EntityID> {
    CURRENT_WORKER_CONTEXT.try_with(|context| context.parent_id.clone()).ok()
}

/// The context is available while a message callback is executed
/// and is propagated to blocking closures spawned from that callback.
pub(crate) fn current_message_inheritance_context() -> MessageInheritanceContext {
    // `try_with()` provides a reference to the stored context.
    // Dereferencing it copies the value because MessageInheritanceContext implements Copy.
    CURRENT_MESSAGE_INHERITANCE_CONTEXT.try_with(|context| *context).unwrap_or_default()
}

/// Returns the current worker execution context, if available.
pub(crate) fn current_worker_context() -> Option<WorkerExecutionContext> {
    CURRENT_WORKER_CONTEXT.try_with(|context| WorkerExecutionContext { worker_id: context.worker_id.clone(), parent_id: context.parent_id.clone() }).ok()
}

/// Executes a closure with the specified worker and message contexts installed.
pub(crate) fn scope_worker_context<F, R>(worker_context: WorkerExecutionContext, message_context: MessageInheritanceContext, f: F) -> R
where
    F: FnOnce() -> R,
{
    CURRENT_WORKER_CONTEXT.sync_scope(worker_context, || CURRENT_MESSAGE_INHERITANCE_CONTEXT.sync_scope(message_context, f))
}

/// Internal command queue owned by WorkerTask.
///
/// Commands received from the Tokio channels are first inserted
/// into this queue before being executed.
///
/// The queue is responsible for preserving the execution policy
/// of each command type (FIFO, LIFO, unique filtering, ...).
pub(crate) struct PendingCommands {
    commands: VecDeque<WorkerCommand>,
}

impl PendingCommands {
    /// Create an empty pending command queue.
    pub(crate) fn new() -> Self {
        Self { commands: VecDeque::new() }
    }

    /// Insert a priority command.
    ///
    /// Priority commands are stored using a LIFO policy.
    pub(crate) fn push_priority(&mut self, command: WorkerCommand) {
        self.commands.push_back(command);
    }

    /// Insert a normal command.
    ///
    /// Normal commands are stored using a FIFO policy.
    pub(crate) fn push_normal(&mut self, command: WorkerCommand) {
        if command.is_unique_message() {
            self.push_unique(command);
        } else {
            self.commands.push_front(command);
        }
    }

    /// Insert a batch of normal commands.
    ///
    /// Commands retain their original order and follow the normal FIFO policy.
    pub(crate) fn push_normal_batch(&mut self, commands: Vec<WorkerCommand>) {
        for command in commands {
            self.push_normal(command);
        }
    }

    /// Insert a batch of priority commands.
    ///
    /// Commands retain their original order and follow the priority LIFO policy.
    /// The batch is inserted ahead of previously pending priority commands.
    pub(crate) fn push_priority_batch(&mut self, commands: Vec<WorkerCommand>) {
        // Reverse insertion is required because pop_next() removes from the back.
        for command in commands.into_iter().rev() {
            self.push_priority(command);
        }
    }

    /// Insert a unique message.
    ///
    /// If another unique message with the same MessageID, regardless
    /// of sender, is already pending, its content is replaced while
    /// preserving its position in the FIFO queue.
    ///
    /// Otherwise, the message is inserted using the normal FIFO
    /// policy.
    pub(crate) fn push_unique(&mut self, command: WorkerCommand) {
        // Search for an already queued unique message with the
        // same MessageID.
        for queued_command in &mut self.commands {
            if queued_command.is_unique_message() && queued_command.message_id() == command.message_id() {
                *queued_command = command;
                return;
            }
        }

        // No equivalent unique message was found.
        //
        // Insert the message using the normal FIFO policy.
        self.commands.push_front(command);
    }

    /// Return the next command to execute.
    pub(crate) fn pop_next(&mut self) -> Option<WorkerCommand> {
        self.commands.pop_back()
    }

    /// Return whether the queue is empty.
    pub(crate) fn is_empty(&self) -> bool {
        self.commands.is_empty()
    }
}

/// An item waiting to be transferred to PendingCommands.
#[derive(Debug)]
enum BatchCollectorItem {
    Single(WorkerCommand),
    Batch(MessageInstanceID),
}

/// Stores commands belonging to an incomplete batch.
#[derive(Debug)]
struct PendingCommandBatch {
    batch_count: usize,
    received_count: usize,
    commands: Vec<Option<WorkerCommand>>,
}

impl PendingCommandBatch {
    /// Create an empty batch with the expected number of commands.
    fn new(batch_count: usize) -> Self {
        Self { batch_count, received_count: 0, commands: std::iter::repeat_with(|| None).take(batch_count).collect() }
    }

    /// Return whether all commands have been received.
    fn is_complete(&self) -> bool {
        self.received_count == self.batch_count
    }
}

/// Ready commands waiting to be transferred to PendingCommands.
enum ReadyWorkerCommands {
    Single(WorkerCommand),
    Batch(Vec<WorkerCommand>),
}

/// Collects worker commands and releases complete batches in reception order.
struct BatchCollector {
    /// Ordered sequence of individual commands and batch placeholders.
    items: VecDeque<BatchCollectorItem>,

    /// Incomplete batches indexed by their unique batch ID.
    batches: HashMap<MessageInstanceID, PendingCommandBatch>,
}

impl BatchCollector {
    /// Create an empty batch collector.
    fn new() -> Self {
        Self { items: VecDeque::new(), batches: HashMap::new() }
    }

    /// Store an incoming command.
    ///
    /// Individual commands are stored directly.
    /// Batch commands are stored in their corresponding batch slot.
    fn push(&mut self, envelope: WorkerCommandEnvelope) -> Result<(), BatchCollectorError> {
        let WorkerCommandEnvelope { command, batch_info } = envelope;

        // Individual commands do not require batch collection.
        let Some(batch_info) = batch_info else {
            self.items.push_back(BatchCollectorItem::Single(command));
            return Ok(());
        };

        // Validate batch metadata before allocating storage.
        if !batch_info.is_valid() {
            return Err(BatchCollectorError::InvalidMetadata);
        }

        let batch_id = batch_info.batch_id;

        // Create the batch placeholder on its first received command.
        if !self.batches.contains_key(&batch_id) {
            self.items.push_back(BatchCollectorItem::Batch(batch_id));
            self.batches.insert(batch_id, PendingCommandBatch::new(batch_info.batch_count));
        }

        // Insert the command at its original batch index.
        {
            let batch = self.batches.get_mut(&batch_id).expect(MWFPanic::Worker_CommandBatchInconsistency.message());

            if batch.batch_count != batch_info.batch_count {
                Err(BatchCollectorError::InconsistentBatchCount)
            } else if batch.commands[batch_info.batch_index].is_some() {
                Err(BatchCollectorError::DuplicateBatchIndex)
            } else {
                batch.commands[batch_info.batch_index] = Some(command);
                batch.received_count += 1;
                Ok(())
            }
        }
    }

    /// Retrieve the next complete item in reception order.
    ///
    /// Returns None when the next item is an incomplete batch.
    fn pop_ready(&mut self) -> Option<ReadyWorkerCommands> {
        // No item is currently available.
        let front_item = self.items.front()?;

        // Individual commands can be transferred immediately.
        if matches!(front_item, BatchCollectorItem::Single(_)) {
            let command = self
                .items
                .pop_front()
                .and_then(|item| match item {
                    BatchCollectorItem::Single(command) => Some(command),
                    BatchCollectorItem::Batch(_) => None,
                })
                .expect(MWFPanic::Worker_CommandBatchInconsistency.message());

            return Some(ReadyWorkerCommands::Single(command));
        }

        // Retrieve the ID of the next batch.
        let batch_id = self
            .items
            .front()
            .and_then(|item| match item {
                BatchCollectorItem::Batch(batch_id) => Some(*batch_id),
                BatchCollectorItem::Single(_) => None,
            })
            .expect(MWFPanic::Worker_CommandBatchInconsistency.message());

        // An incomplete batch blocks subsequent items on this channel.
        let batch_is_complete = self.batches.get(&batch_id).expect(MWFPanic::Worker_CommandBatchInconsistency.message()).is_complete();

        if !batch_is_complete {
            return None;
        }

        // Remove the completed batch placeholder.
        self.items.pop_front().filter(|item| matches!(item, BatchCollectorItem::Batch(removed_id) if *removed_id == batch_id)).expect(MWFPanic::Worker_CommandBatchInconsistency.message());

        // Remove the completed batch data.
        let batch = self.batches.remove(&batch_id).expect(MWFPanic::Worker_CommandBatchInconsistency.message());

        // Reconstruct the original command order using batch_index.
        let commands = batch.commands.into_iter().map(|command| command.expect(MWFPanic::Worker_CommandBatchInconsistency.message())).collect();

        Some(ReadyWorkerCommands::Batch(commands))
    }

    /// Transfer all currently complete items to PendingCommands.
    fn push_ready_commands(&mut self, pending_commands: &mut PendingCommands, priority: bool) {
        while let Some(ready_commands) = self.pop_ready() {
            match ready_commands {
                ReadyWorkerCommands::Single(command) => {
                    if priority {
                        pending_commands.push_priority(command);
                    } else {
                        pending_commands.push_normal(command);
                    }
                }

                ReadyWorkerCommands::Batch(commands) => {
                    if priority {
                        pending_commands.push_priority_batch(commands);
                    } else {
                        pending_commands.push_normal_batch(commands);
                    }
                }
            }
        }
    }

    /// Return whether the next item is an incomplete batch.
    ///
    /// This is used to prevent execution of older pending priority commands
    /// before the new priority batch has been fully received.
    fn has_incomplete_batch_at_front(&self) -> bool {
        let Some(BatchCollectorItem::Batch(batch_id)) = self.items.front() else {
            return false;
        };

        self.batches.get(batch_id).is_some_and(|batch| !batch.is_complete())
    }
}

/// Errors indicating invalid internal batch metadata.
#[derive(Debug)]
enum BatchCollectorError {
    InvalidMetadata,
    InconsistentBatchCount,
    DuplicateBatchIndex,
}

/// Collect an incoming envelope and transfer complete commands to PendingCommands.
fn receive_worker_command_envelope(envelope: WorkerCommandEnvelope, batch_collector: &mut BatchCollector, pending_commands: &mut PendingCommands, priority: bool) {
    // Invalid batch metadata indicates an internal MWF communication error.
    batch_collector.push(envelope).expect(MWFPanic::Worker_CommandBatchInconsistency.message());

    // Only complete batches and commands preceding them can be transferred.
    batch_collector.push_ready_commands(pending_commands, priority);
}

/// Spawn the Tokio task associated with a worker instance.
///
/// Ownership of the worker instance is transferred to the
/// spawned Tokio task.
///
/// After this function returns:
/// - MWF owns the command Senders and the JoinHandle.
/// - WorkerTask owns the worker instance and the Receiver channels.
///
/// The spawned Tokio task executes the complete worker
/// lifecycle, including initialization, message processing
/// and shutdown.
pub(crate) fn spawn_worker_task(worker: Box<dyn Worker + Send>, normal_receiver_channel: WorkerNormalReceiverChannel, priority_receiver_channel: WorkerPriorityReceiverChannel, worker_id: WorkerID, parent_id: EntityID) -> JoinHandle<()> {
    tokio::spawn(async move {
        // Keep the worker ID and parent ID available throughout the complete task lifecycle.
        let worker_context = WorkerExecutionContext { worker_id: worker_id.clone(), parent_id: parent_id.clone() };
        // Keep a separate copy for panic reporting and registry cleanup.
        let task_worker_id = worker_id.clone();

        // Keep the worker execution context available throughout the task lifecycle.
        CURRENT_WORKER_CONTEXT
            .scope(worker_context, async move {
                // Execute the worker task while catching Rust panics.
                //
                // Ok(())           => normal termination.
                // Err(payload)     => worker panicked.
                //
                // Native crashes (unsafe/DLL) are not recoverable.
                let result = AssertUnwindSafe(worker_task(worker, normal_receiver_channel, priority_receiver_channel, worker_id, parent_id)).catch_unwind().await;

                match result {
                    Ok(()) => {
                        // Nothing to do.
                    }

                    Err(payload) => {
                        let panic_error = if let Some(message) = payload.downcast_ref::<&str>() {
                            anyhow::anyhow!("{}", message)
                        } else if let Some(message) = payload.downcast_ref::<String>() {
                            anyhow::anyhow!("{}", message)
                        } else {
                            anyhow::anyhow!("Unknown panic")
                        };

                        // Store the panic in MWFErr if the framework is still initialized.
                        MWFErr::record_worker_error(&task_worker_id, Some("worker_task".into()), &panic_error);

                        // Log the panic in MWFLog if the framework is still initialized.
                        MWFLog::log_worker_event(Instant::now(), &task_worker_id, LogAction::WorkerPanic, LogStatus::Error);

                        // Abort or framework shutdown may already have removed the worker.
                        let mut mwf_data_guard = MWF_WRK_DATA.write().expect(MWFPanic::MWFWrkData_WriteLockPoisoned.message());

                        if let Some(mwf_data) = mwf_data_guard.as_mut() {
                            if mwf_data.worker_registry.contains_worker(&task_worker_id) {
                                // Update the worker state before removing it from the Registry.
                                let _ = mwf_data.worker_registry.set_worker_state(&task_worker_id, WorkerState::Panicked);

                                let _ = mwf_data.worker_registry.remove_worker(&task_worker_id);
                            }
                        }

                        // Remove the worker from the selected logging list.
                        let _ = MWFLog::remove_logged_worker(&task_worker_id);

                        drop(mwf_data_guard);

                        // Wake up all waiters interested in worker initialization and shutdown events.
                        MWF_WRK_CLOSE_NOTIFY.notify_waiters();
                        MWF_WRK_INIT_NOTIFY.notify_waiters();
                    }
                }
            })
            .await;
    })
}

/// Execute a business message.
///
/// This helper executes the message callback with its internal inheritance context,
/// reports errors and logs the complete message lifecycle.
async fn execute_message(worker: &mut Box<dyn Worker + Send>, worker_id: &WorkerID, message: WorkerMessage, inheritance_context: MessageInheritanceContext, priority: bool, wait_completion: bool) -> Result<(), WorkerError> {
    let action_start_timer = Instant::now();
    let log_action = LogAction::WorkerMessage { message_instance_id: message.message_instance_id, sender_id: message.sender_id.clone(), message_id: message.message_id.clone(), priority, wait_completion };
    let sender_id = message.sender_id.clone();
    let message_id = message.message_id.clone();

    // Before callback
    MWFLog::log_worker_event(action_start_timer, worker_id, log_action.clone(), LogStatus::Start);

    // Ignore the inherited message flow context if its flow has already been closed.
    let context_to_install = match inheritance_context.message_flow_id {
        Some(message_flow_id) if is_message_flow_active_for_worker(message_flow_id, worker_id) => inheritance_context,
        _ => MessageInheritanceContext::default(),
    };

    // Make this context available while the worker processes the message.
    //
    // `worker.on_message(message)` creates a Future representing the asynchronous callback.
    // `scope()` makes `context_to_install` available through
    // CURRENT_MESSAGE_INHERITANCE_CONTEXT while Tokio executes that Future.
    // This allows the callback and the functions it calls to retrieve the current context
    // without having to receive it as an explicit function parameter.
    // The context remains available across `.await` points during the callback.
    // The final `.await` waits for the scoped callback to finish and returns its result.
    let result = CURRENT_MESSAGE_INHERITANCE_CONTEXT.scope(context_to_install, worker.on_message(message)).await;

    match &result {
        Ok(()) => {
            // Callback success
            MWFLog::log_worker_event(action_start_timer, worker_id, log_action, LogStatus::Ok);
        }

        Err(error) => {
            let error_context = format!("on_message -> MessageID={}, SenderID={}", message_id, sender_id);
            // Callback error
            MWFErr::record_worker_error(worker_id, Some(error_context), error);
            MWFLog::log_worker_event(action_start_timer, worker_id, log_action, LogStatus::Error);
        }
    }

    result
}

/// Execute the complete lifecycle of a worker.
///
/// This async function is executed by the Tokio task created by
/// spawn_worker_task().
///
/// The worker instance is created by the registered
/// workerConstructor before being transferred to this task.
///
/// Responsibilities:
/// - Own the worker instance.
/// - Receive lifecycle commands and business messages.
/// - Execute worker callbacks.
/// - Collect commands from the Tokio channels.
/// - Schedule command execution through PendingCommands.
/// - Update the Registry.
/// - Report errors and log worker activity.
/// - Terminate when the worker is closed.
async fn worker_task(worker: Box<dyn Worker + Send>, normal_receiver_channel: WorkerNormalReceiverChannel, priority_receiver_channel: WorkerPriorityReceiverChannel, worker_id: WorkerID, _parent_id: EntityID) {
    let _cleanup_guard = WorkerTaskCleanupGuard { worker_id: worker_id.clone() };

    // WorkerTask owns the worker instance.
    //
    // All worker callbacks are executed
    // inside this Tokio task.
    let mut worker = worker;
    let mut normal_receiver_channel = normal_receiver_channel;
    let mut priority_receiver_channel = priority_receiver_channel;

    // Local command queue.
    //
    // Commands received from the Tokio channels are first
    // collected into this queue before being executed.
    //
    // The queue preserves the scheduling policy of each
    // command type (FIFO, LIFO, ...).
    let mut pending_commands = PendingCommands::new();

    // Collect incomplete normal and priority command batches independently.
    let mut normal_batch_collector = BatchCollector::new();
    let mut priority_batch_collector = BatchCollector::new();

    loop {
        // Wait when no command is ready or when a priority batch is incomplete.
        //
        // A priority batch must be fully collected before any pending command
        // can execute. Otherwise, an older priority command could overtake it.
        if pending_commands.is_empty() || priority_batch_collector.has_incomplete_batch_at_front() {
            tokio::select! {
                envelope = priority_receiver_channel.recv() => {
                    receive_worker_command_envelope(
                        envelope.expect(MWFPanic::Worker_PriorityChannelClosed.message()),
                        &mut priority_batch_collector,
                        &mut pending_commands,
                        true,
                    );
                }

                envelope = normal_receiver_channel.recv() => {
                    receive_worker_command_envelope(
                        envelope.expect(MWFPanic::Worker_NormalChannelClosed.message()),
                        &mut normal_batch_collector,
                        &mut pending_commands,
                        false,
                    );
                }
            }
        }

        // Collect all currently available priority envelopes.
        while let Ok(envelope) = priority_receiver_channel.try_recv() {
            receive_worker_command_envelope(envelope, &mut priority_batch_collector, &mut pending_commands, true);
        }

        // Collect all currently available normal envelopes.
        while let Ok(envelope) = normal_receiver_channel.try_recv() {
            receive_worker_command_envelope(envelope, &mut normal_batch_collector, &mut pending_commands, false);
        }

        // Do not execute anything while a priority batch is incomplete.
        if priority_batch_collector.has_incomplete_batch_at_front() {
            continue;
        }

        // An incomplete normal batch may leave the command queue empty.
        let Some(command) = pending_commands.pop_next() else {
            continue;
        };

        match command {
            // Execute worker initialization.
            //
            // MWF has already changed the worker state from
            // Created to Initializing before sending this command.
            //
            // WorkerTask is responsible for marking the worker
            // as Initialized only after on_init() completes.
            WorkerCommand::Init { init_data } => {
                let action_start_timer = Instant::now();
                // Before on_init().
                MWFLog::log_worker_event(action_start_timer, &worker_id, LogAction::WorkerInit, LogStatus::Start);

                let result_init = worker.on_init(init_data).await;

                // Publish successful initialization.
                //
                // The worker is now fully initialized and can
                // receive business messages.
                let mut mwf_data_guard = MWF_WRK_DATA.write().expect(MWFPanic::MWFWrkData_WriteLockPoisoned.message());
                let mwf_data = mwf_data_guard.as_mut().expect(MWFPanic::MWFWrkData_Missing.message());
                match &result_init {
                    Ok(()) => {
                        mwf_data.worker_registry.set_worker_state(&worker_id, WorkerState::Initialized).expect(MWFPanic::Registry_WorkerMissing.message());
                        MWFLog::log_worker_event(action_start_timer, &worker_id, LogAction::WorkerInit, LogStatus::Ok);
                    }
                    Err(error) => {
                        MWFErr::record_worker_error(&worker_id, Some("on_init".into()), error);
                        mwf_data.worker_registry.set_worker_state(&worker_id, WorkerState::InitFailed).expect(MWFPanic::Registry_WorkerMissing.message());
                        MWFLog::log_worker_event(action_start_timer, &worker_id, LogAction::WorkerInit, LogStatus::Error);
                    }
                }
                drop(mwf_data_guard);

                // Wake up all waiters interested in worker
                // initialization events.
                MWF_WRK_INIT_NOTIFY.notify_waiters();
            }

            // Execute a business message.
            //
            // Messages are processed through the same FIFO queue
            // as lifecycle commands (like Init or Close).
            //
            // This guarantees that a message accepted before a
            // Close command is always processed before worker
            // shutdown begins.
            WorkerCommand::Message { message, inheritance_context, priority, unique: _ } => {
                let _ = execute_message(&mut worker, &worker_id, message, inheritance_context, priority, false).await;
            }

            // Execute a business message.
            //
            // MWF is blocked waiting for confirmation that on_message()
            // has completed.
            //
            // Messages are processed through the same FIFO queue
            // as lifecycle commands (like Init or Close).
            //
            // This guarantees that a message accepted before a
            // Close command is always processed before worker
            // shutdown begins.
            WorkerCommand::MessageAndWaitCompletion { reply_sender, message, inheritance_context, priority } => {
                let result_message = execute_message(&mut worker, &worker_id, message, inheritance_context, priority, true).await;

                let _ = reply_sender.send(result_message);
            }

            // Execute worker shutdown.
            //
            // MWF has already changed the worker state from
            // Initialized to Closing before sending this command.
            //
            // WorkerTask is responsible for removing the worker
            // from the Registry only after on_close() completes.
            WorkerCommand::Close { close_data } => {
                let action_start_timer = Instant::now();
                // Before on_close().
                MWFLog::log_worker_event(action_start_timer, &worker_id, LogAction::WorkerClose, LogStatus::Start);

                let result_close = worker.on_close(close_data).await;

                // Mark the worker as Closed.
                //
                // Closed indicates that the worker lifecycle
                // completed successfully.
                let mut mwf_data_guard = MWF_WRK_DATA.write().expect(MWFPanic::MWFWrkData_WriteLockPoisoned.message());
                let mwf_data = mwf_data_guard.as_mut().expect(MWFPanic::MWFWrkData_Missing.message());
                match &result_close {
                    Ok(()) => {
                        mwf_data.worker_registry.set_worker_state(&worker_id, WorkerState::Closed).expect(MWFPanic::Registry_WorkerMissing.message());
                        MWFLog::log_worker_event(action_start_timer, &worker_id, LogAction::WorkerClose, LogStatus::Ok);
                        // Remove the worker from the Registry.
                        //
                        // Once removed, the worker is no longer visible
                        // to MWF and cannot receive new commands.
                        mwf_data.worker_registry.remove_worker(&worker_id).expect(MWFPanic::Registry_WorkerMissing.message());
                        let _ = MWFLog::remove_logged_worker(&worker_id);
                    }
                    Err(error) => {
                        MWFErr::record_worker_error(&worker_id, Some("on_close".into()), error);
                        mwf_data.worker_registry.set_worker_state(&worker_id, WorkerState::CloseFailed).expect(MWFPanic::Registry_WorkerMissing.message());
                        MWFLog::log_worker_event(action_start_timer, &worker_id, LogAction::WorkerClose, LogStatus::Error);
                    }
                }

                drop(mwf_data_guard);

                // Wake up all waiters interested in worker
                // shutdown events.
                MWF_WRK_CLOSE_NOTIFY.notify_waiters();

                // Terminate the Tokio task associated with
                // this worker.
                break;
            }
        }
    }
}

/// Unit tests for BatchCollector and batch scheduling.
///
/// These tests verify that:
/// - Interleaved batches are collected independently using their batch IDs.
/// - Commands are reconstructed using their original batch indices.
/// - Normal batches retain FIFO ordering.
/// - Priority batches retain their internal order while following the LIFO policy between batches.
/// - An individual command cannot bypass an incomplete batch.
/// - Individual commands and batches retain the expected FIFO and LIFO scheduling policies.
#[cfg(test)]
mod batch_collector_tests {
    use super::BatchCollector;
    use super::PendingCommands;

    use crate::channel::{WorkerCommand, WorkerCommandBatchInfo, WorkerCommandEnvelope};
    use crate::mwf_wrk::types::{EntityID, MessageID, MessageInheritanceContext, MessageInstanceID, WorkerID, WorkerMessage};

    /// Create a test message envelope belonging to a batch.
    fn create_test_batch_envelope(batch_id: MessageInstanceID, batch_index: usize, batch_count: usize, message_id: &str, message_instance_id: MessageInstanceID, priority: bool) -> WorkerCommandEnvelope {
        let sender_id = EntityID::new_external("TEST");
        let receiver_id = WorkerID::new("TEST_WORKER");
        let message_id = MessageID::new(message_id);

        let message = WorkerMessage::new(&sender_id, &receiver_id, &message_id, message_instance_id, &());

        let command = WorkerCommand::Message { message, inheritance_context: MessageInheritanceContext::default(), priority, unique: false };

        let batch_info = WorkerCommandBatchInfo::new(batch_id, batch_index, batch_count);

        WorkerCommandEnvelope::batch(command, batch_info)
    }

    /// Create a test envelope for an individual command.
    fn create_test_single_envelope(message_id: &str, message_instance_id: MessageInstanceID, priority: bool) -> WorkerCommandEnvelope {
        let sender_id = EntityID::new_external("TEST");
        let receiver_id = WorkerID::new("TEST_WORKER");
        let message_id = MessageID::new(message_id);

        let message = WorkerMessage::new(&sender_id, &receiver_id, &message_id, message_instance_id, &());

        let command = WorkerCommand::Message { message, inheritance_context: MessageInheritanceContext::default(), priority, unique: false };

        WorkerCommandEnvelope::single(command)
    }

    /// Collect interleaved batches and return their execution order.
    ///
    /// Batch A arrives before batch B, but their individual commands are interleaved.
    /// The second command of batch A is deliberately received before its first command.
    fn collect_interleaved_batches(priority: bool) -> Vec<String> {
        let mut batch_collector = BatchCollector::new();
        let mut pending_commands = PendingCommands::new();

        // Batch identifiers.
        let batch_a_id = 100;
        let batch_b_id = 200;

        // Commands arrive interleaved and out of their original batch order.
        let incoming_messages = [(batch_a_id, 1, "A1", 101), (batch_b_id, 0, "B0", 200), (batch_a_id, 0, "A0", 100), (batch_b_id, 1, "B1", 201)];

        for (received_index, (batch_id, batch_index, message_id, message_instance_id)) in incoming_messages.into_iter().enumerate() {
            let envelope = create_test_batch_envelope(batch_id, batch_index, 2, message_id, message_instance_id, priority);

            batch_collector.push(envelope).expect("Valid test batch metadata must be accepted");

            batch_collector.push_ready_commands(&mut pending_commands, priority);

            match received_index {
                // Both batches are incomplete.
                0 | 1 => {
                    assert!(pending_commands.is_empty());
                    assert!(batch_collector.has_incomplete_batch_at_front());
                }

                // Batch A is complete, but batch B still blocks subsequent items.
                2 => {
                    assert!(!pending_commands.is_empty());
                    assert!(batch_collector.has_incomplete_batch_at_front());
                }

                // Both batches are complete.
                3 => {
                    assert!(!batch_collector.has_incomplete_batch_at_front());
                }

                _ => unreachable!(),
            }
        }

        // All batch data must have been transferred out of the collector.
        assert!(batch_collector.items.is_empty());
        assert!(batch_collector.batches.is_empty());

        // Retrieve the commands in their final execution order.
        let mut received_message_ids = Vec::new();

        while let Some(command) = pending_commands.pop_next() {
            let message_id = command.message_id().expect("Test command must contain a message ID");

            received_message_ids.push(message_id.as_str().to_owned());
        }

        received_message_ids
    }

    /// Collect a batch interleaved with an individual command and return their execution order.
    ///
    /// The individual command arrives after the first batch command but before the batch is complete.
    /// It must not bypass the incomplete batch.
    fn collect_batch_and_single_interleaving(priority: bool) -> Vec<String> {
        let mut batch_collector = BatchCollector::new();
        let mut pending_commands = PendingCommands::new();

        let batch_id = 300;

        // The individual command is received between the two commands of the batch.
        let incoming_envelopes = [create_test_batch_envelope(batch_id, 0, 2, "A0", 301, priority), create_test_single_envelope("B", 400, priority), create_test_batch_envelope(batch_id, 1, 2, "A1", 302, priority)];

        for (received_index, envelope) in incoming_envelopes.into_iter().enumerate() {
            batch_collector.push(envelope).expect("Valid test batch metadata must be accepted");

            batch_collector.push_ready_commands(&mut pending_commands, priority);

            match received_index {
                // The batch is incomplete. No command can be transferred.
                0 | 1 => {
                    assert!(pending_commands.is_empty());
                    assert!(batch_collector.has_incomplete_batch_at_front());
                }

                // The batch is complete. The batch and the following individual command are now ready.
                2 => {
                    assert!(!pending_commands.is_empty());
                    assert!(!batch_collector.has_incomplete_batch_at_front());
                }

                _ => unreachable!(),
            }
        }

        // All commands must have been transferred out of the collector.
        assert!(batch_collector.items.is_empty());
        assert!(batch_collector.batches.is_empty());

        // Retrieve the commands in their final execution order.
        let mut received_message_ids = Vec::new();

        while let Some(command) = pending_commands.pop_next() {
            let message_id = command.message_id().expect("Test command must contain a message ID");

            received_message_ids.push(message_id.as_str().to_owned());
        }

        received_message_ids
    }

    #[test]
    fn interleaved_batches_preserve_fifo_and_priority_ordering() {
        // Normal batches follow FIFO ordering between batches.
        assert_eq!(collect_interleaved_batches(false), vec!["A0", "A1", "B0", "B1"],);

        // Priority batches follow LIFO ordering between batches,
        // while preserving the original order within each batch.
        assert_eq!(collect_interleaved_batches(true), vec!["B0", "B1", "A0", "A1"],);
    }

    #[test]
    fn interleaved_single_command_does_not_bypass_incomplete_batch() {
        // Normal commands follow FIFO ordering.
        assert_eq!(collect_batch_and_single_interleaving(false), vec!["A0", "A1", "B"]);

        // Priority commands follow LIFO ordering,
        // while preserving the original order within the batch.
        assert_eq!(collect_batch_and_single_interleaving(true), vec!["B", "A0", "A1"]);
    }
}
