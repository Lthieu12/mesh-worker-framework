use super::super::MWFWrk;
use crate::channel::WorkerChannel;
use crate::mwf::MWFError;
use crate::mwf_wrk::types::{EntityID, MessageData, MessageID, WorkerID};

impl MWFWrk {
    /// Sends multiple priority messages to a worker.
    ///
    /// Each message ID is associated with the message data at the same index.
    /// Both collections must have the same length, otherwise `MWFError::Messages_DataCountMismatch` is returned.
    ///
    /// An empty batch returns `Ok(())`.
    ///
    /// All message IDs are validated before the batch is sent.
    /// If any message ID is invalid, the entire batch is rejected.
    ///
    /// The batch is admitted as a whole. This function waits until sufficient channel capacity is available.
    /// Batches exceeding the channel's maximum capacity are rejected immediately.
    ///
    /// Priority messages are processed before pending normal messages and follow the LIFO scheduling policy.
    /// Messages within the batch retain their original order.
    ///
    /// `message_ids` elements must implement `Into<MessageID> + Clone`.
    pub async fn send_priority_messages<TMessageID>(sender_id: &EntityID, receiver_id: &WorkerID, message_ids: &[TMessageID], message_data: &[MessageData]) -> Result<(), MWFError>
    where
        TMessageID: Into<MessageID> + Clone,
    {
        Self::send_messages_internal(sender_id, receiver_id, message_ids, message_data, WorkerChannel::Priority).await
    }
}
