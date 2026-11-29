use super::super::MWFWrk;
use crate::channel::WorkerChannel;
use crate::channel::WorkerCommand;
use crate::channel::get_sender_channel_for_batch;
use crate::channel::send_worker_commands;
use crate::mwf::MWF;
use crate::mwf::MWFError;
use crate::mwf_wrk::types::EntityID;
use crate::mwf_wrk::types::MessageData;
use crate::mwf_wrk::types::MessageID;
use crate::mwf_wrk::types::WorkerID;
use crate::mwf_wrk::types::WorkerMessage;

impl MWFWrk {
    /// Send multiple messages through the specified worker channel.
    pub(crate) async fn send_messages_internal<TMessageID>(sender_id: &EntityID, receiver_id: &WorkerID, message_ids: &[TMessageID], message_data: &[MessageData], channel: WorkerChannel) -> Result<(), MWFError>
    where
        TMessageID: Into<MessageID> + Clone,
    {
        // Ensure MWF is initialized and the current worker is still registered, when called from a worker context.
        drop(MWF::validate_api_context()?);

        // Validate the sender entity identifier.
        if !sender_id.is_valid() {
            return Err(MWFError::Entity_Invalid { entity_id: sender_id.clone() });
        }

        // Validate that both collections have the same number of elements.
        if message_ids.len() != message_data.len() {
            return Err(MWFError::Messages_DataCountMismatch { message_id_count: message_ids.len(), message_data_count: message_data.len() });
        }

        // An empty batch does not modify the worker queue.
        if message_ids.is_empty() {
            return Ok(());
        }

        // Convert and validate all message identifiers before preparing any commands.
        let message_ids: Vec<MessageID> = message_ids.iter().map(|message_id| message_id.clone().into()).collect();

        for message_id in &message_ids {
            if !message_id.is_valid() {
                return Err(MWFError::Message_Invalid { message_id: message_id.clone() });
            }
        }

        // Determine the message priority.
        let priority = match &channel {
            WorkerChannel::Normal => false,
            WorkerChannel::Priority => true,
        };

        // Retrieve the sender channel and validate the maximum batch capacity
        // before generating message instance IDs or cloning message data.
        let (sender_channel, timeout_ms) = get_sender_channel_for_batch(sender_id, receiver_id, channel, message_ids.len())?;

        // Inherit the current message flow only when sending to the same worker.
        let inheritance_context = Self::get_message_inheritance_context_for_receiver(receiver_id);

        // Generate a unique instance ID for every message.
        let message_instance_ids = (0..message_ids.len()).map(|_| Self::generate_message_instance_id()).collect::<Result<Vec<_>, _>>()?;

        // Use the first message instance ID as the batch ID.
        let Some(&batch_id) = message_instance_ids.first() else {
            return Ok(());
        };

        // Prepare all worker commands before admitting any of them.
        let commands = message_ids
            .iter()
            .zip(message_data.iter())
            .zip(message_instance_ids)
            .map(|((message_id, message_data), message_instance_id)| {
                let framework_message = WorkerMessage::from_message_data(sender_id, receiver_id, message_id, message_instance_id, message_data.clone());

                WorkerCommand::Message { message: framework_message, inheritance_context, priority, unique: false }
            })
            .collect();

        // Send the complete batch to the target worker.
        send_worker_commands(sender_id, receiver_id, sender_channel, timeout_ms, batch_id, commands).await
    }
}
