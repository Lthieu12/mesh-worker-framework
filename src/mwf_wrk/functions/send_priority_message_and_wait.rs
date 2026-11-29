use super::super::MWFWrk;
use crate::channel::WorkerChannel;
use crate::mwf::MWFError;
use crate::mwf_wrk::types::EntityID;
use crate::mwf_wrk::types::MessageID;
use crate::mwf_wrk::types::MessageWaitMode;
use crate::mwf_wrk::types::WorkerID;

impl MWFWrk {
    /// Sends a priority message and waits for the requested completion mode.
    ///
    /// Priority messages are processed before pending normal messages and follow the LIFO
    /// scheduling policy among pending priority messages. `message_id` may be any type that
    /// implements `Into<MessageID> + Clone`.
    ///
    /// The completion mode determines what the caller waits for:
    /// - `WaitThisMessage`: completion of the receiver's `on_message()` callback.
    /// - `WaitThisMessageFlow`: explicit completion of the MessageFlow through
    ///   `message_flow_end()`.
    ///
    /// Two independent timeouts may apply. `timeout_ms` limits the entire operation, including
    /// message admission and waiting for the requested completion. The receiver's
    /// `channel_reservation_timeout_ms` limits only the wait for channel capacity during admission.
    /// If the reservation timeout expires first, `MWFError::Worker_ChannelReservationTimeout`
    /// is returned. If `timeout_ms` expires first, `MWFError::Operation_Timeout` is returned.
    /// Setting `timeout_ms` to `None` disables the operation-level timeout but does not disable
    /// the channel reservation timeout.
    ///
    /// A timeout does not cancel a message that has already been accepted by the worker. For
    /// `WaitThisMessageFlow`, the MessageFlow remains active until `message_flow_end()` is called
    /// or the worker task terminates.
    ///
    /// # Arguments
    ///
    /// * `sender_id` - Entity sending the message.
    /// * `receiver_id` - Worker receiving the message.
    /// * `message_id` - Identifier describing the message purpose.
    /// * `wait_mode` - Completion condition that the caller waits for.
    /// * `message_data` - Application-defined data carried by the message or messages.
    /// * `timeout_ms` - Optional timeout in milliseconds for the entire operation. `None` disables
    ///   this operation-level timeout but does not disable the receiver channel reservation timeout.
    ///
    /// # Returns
    ///
    /// `Ok(())` when the requested completion is reached, or an `MWFError` if admission fails,
    /// the worker or callback fails, the MessageFlow fails, or either applicable timeout expires.
    pub async fn send_priority_message_and_wait<TMessageID, TMessageData>(sender_id: &EntityID, receiver_id: &WorkerID, message_id: &TMessageID, wait_mode: MessageWaitMode, message_data: &TMessageData, timeout_ms: Option<u64>) -> Result<(), MWFError>
    where
        TMessageID: Into<MessageID> + Clone,
        TMessageData: Clone + Send + Sync + 'static,
    {
        Self::send_message_and_wait_internal(sender_id, receiver_id, message_id, wait_mode, message_data, timeout_ms, WorkerChannel::Priority).await
    }
}
