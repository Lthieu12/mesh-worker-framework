use super::super::MWFWrk;
use crate::channel::WorkerChannel;
use crate::mwf::MWFError;
use crate::mwf_wrk::types::{EntityID, MessageData, MessageID, WorkerID};

impl MWFWrk {
    /// Sends multiple priority messages to a worker through its priority command channel.
    ///
    /// Each message ID is associated with the message data at the same index. Both slices must
    /// have the same length. An empty batch returns successfully without sending any messages.
    /// All message IDs are validated before admission; if any ID is invalid, the entire batch is
    /// rejected.
    ///
    /// The batch is admitted as a whole. It must fit within the channel's maximum capacity, and
    /// sufficient capacity for the complete batch must become available within the receiver's
    /// configured `channel_reservation_timeout_ms`. If the reservation times out, no message
    /// from the batch is admitted. Priority messages are processed before pending normal messages
    /// and follow the LIFO scheduling policy. Messages within the batch retain their original order.
    ///
    /// `message_ids` elements must implement `Into<MessageID> + Clone`.
    ///
    /// # Arguments
    ///
    /// * `sender_id` - Entity sending the message.
    /// * `receiver_id` - Worker receiving the message.
    /// * `message_ids` - Message identifiers, each associated with the message data at the same index.
    /// * `message_data` - Application-defined data carried by the message or messages.
    ///
    /// # Returns
    ///
    /// `Ok(())` if the complete batch is admitted, or an `MWFError` if validation fails, the batch
    /// exceeds channel capacity, the worker is unavailable, or the reservation times out.
    pub async fn send_priority_messages<TMessageID>(sender_id: &EntityID, receiver_id: &WorkerID, message_ids: &[TMessageID], message_data: &[MessageData]) -> Result<(), MWFError>
    where
        TMessageID: Into<MessageID> + Clone,
    {
        Self::send_messages_internal(sender_id, receiver_id, message_ids, message_data, WorkerChannel::Priority).await
    }
}
