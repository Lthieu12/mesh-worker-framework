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
    /// The receiver's `channel_reservation_timeout_ms` limits the time spent
    /// waiting for channel capacity during message admission.
    ///
    /// `timeout_ms` limits only the time spent waiting for the requested
    /// completion, starting after successful message admission.
    ///
    /// Setting `timeout_ms` to `None` disables the completion timeout but
    /// does not disable the channel reservation timeout.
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
    /// * `timeout_ms` - Optional timeout in milliseconds for waiting for the
    ///   requested completion, starting after successful message admission.
    ///   `None` disables this timeout.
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
