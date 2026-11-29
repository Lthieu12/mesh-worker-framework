use std::time::Duration;
use tokio::sync::oneshot;

use crate::channel::{WorkerChannel, WorkerCommand, send_worker_command};
use crate::mwf::MWFError;
use crate::mwf_wrk::types::{EntityID, MessageFlowID, MessageID, MessageInheritanceContext, MessageInstanceID, WorkerID, WorkerMessage};

use crate::wait_registry::register_message_flow;

/// Send a message and wait until its entire message flow has completed.
#[allow(clippy::too_many_arguments)]
pub(crate) async fn wait_message_flow<TMessageData>(
    sender_id: &EntityID,
    receiver_id: &WorkerID,
    message_id: &MessageID,
    message_instance_id: MessageInstanceID,
    message_flow_id: MessageFlowID,
    message_data: &TMessageData,
    timeout_ms: Option<u64>,
    priority: bool,
    channel: WorkerChannel,
) -> Result<(), MWFError>
where
    TMessageData: Clone + Send + Sync + 'static,
{
    // Register the new flow before submitting its initial message.
    let (flow_reply_sender, flow_reply_receiver) = oneshot::channel::<Result<(), MWFError>>();

    let mut flow_registration_guard = register_message_flow(message_flow_id, receiver_id.clone(), flow_reply_sender)?;

    // Associate the new flow with its initial message command.
    let inheritance_context = MessageInheritanceContext { message_flow_id: Some(message_flow_id) };

    let framework_message = WorkerMessage::new(sender_id, receiver_id, message_id, message_instance_id, message_data);

    // Submit the initial message.
    // Channel admission is governed by the receiver's channel reservation timeout.
    send_worker_command(sender_id, receiver_id, channel, WorkerCommand::Message { message: framework_message, inheritance_context, priority, unique: false }).await?;

    // Preserve the registration after successful submission.
    flow_registration_guard.disarm();

    // Wait for explicit MessageFlow completion.
    let wait_future = async {
        match flow_reply_receiver.await {
            Ok(worker_result) => worker_result,
            Err(_) => Err(MWFError::Worker_ChannelClosed),
        }
    };

    // Apply the timeout only to the wait for MessageFlow completion.
    match timeout_ms {
        Some(timeout_ms) => tokio::time::timeout(Duration::from_millis(timeout_ms), wait_future).await.map_err(|_| MWFError::Operation_Timeout)?,
        None => wait_future.await,
    }
}
