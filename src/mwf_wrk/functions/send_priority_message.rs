use super::super::MWFWrk;
use crate::channel::WorkerChannel;
use crate::mwf::MWFError;
use crate::mwf_wrk::types::EntityID;
use crate::mwf_wrk::types::MessageID;
use crate::mwf_wrk::types::WorkerID;

impl MWFWrk {
    /// Sends a priority message to a worker through its priority command channel.
    ///
    /// Priority messages are processed before pending normal messages. Pending priority messages
    /// follow the LIFO scheduling policy.
    ///
    /// `message_id` may be any type that implements `Into<MessageID> + Clone`.
    ///
    /// Message admission waits up to the receiver's configured
    /// `channel_reservation_timeout_ms` for sufficient channel capacity. If the reservation times
    /// out, the message is not admitted and `MWFError::Worker_ChannelReservationTimeout` is returned.
    ///
    /// # Arguments
    ///
    /// * `sender_id` - Entity sending the message.
    /// * `receiver_id` - Worker receiving the message.
    /// * `message_id` - Identifier describing the message purpose.
    /// * `message_data` - Application-defined data carried by the message or messages.
    ///
    /// # Returns
    ///
    /// `Ok(())` if the message is admitted, or an `MWFError` if the sender, message, or receiver is
    /// invalid, the worker is unavailable, or the reservation times out.
    pub async fn send_priority_message<TMessageID, TMessageData>(sender_id: &EntityID, receiver_id: &WorkerID, message_id: &TMessageID, message_data: &TMessageData) -> Result<(), MWFError>
    where
        TMessageID: Into<MessageID> + Clone,
        TMessageData: Clone + Send + Sync + 'static,
    {
        Self::send_message_internal(sender_id, receiver_id, message_id, message_data, WorkerChannel::Priority).await
    }
}
