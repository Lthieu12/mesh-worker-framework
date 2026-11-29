//! Tests for worker channel reservation timeouts.
//!
//! These tests verify that:
//! - Individual normal and priority sends time out when their channels are full.
//! - Normal and priority batch sends time out without partially admitting a batch.
//! - A timed-out worker close restores the worker to the Initialized state.
//! - Cancelling a pending worker close restores the worker to the Initialized state.

use std::future::{Future, poll_fn};
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use serial_test::serial;
use tokio::sync::{Semaphore, mpsc, oneshot};

use mwf::*;

const RESERVATION_TIMEOUT_MS: u64 = 200;
const TEST_TIMEOUT: Duration = Duration::from_secs(3);

/// Initialization data for the reservation timeout test worker.
#[derive(Clone)]
struct ReservationTimeoutWorkerConfiguration {
    blocker_started_sender: mpsc::UnboundedSender<()>,
    blocker_release: Arc<Semaphore>,
    received_message_sender: mpsc::UnboundedSender<String>,
}

/// Worker used to block message processing while its channels are filled.
struct ReservationTimeoutTestWorker {
    configuration: Option<ReservationTimeoutWorkerConfiguration>,
}

#[async_trait]
impl Worker for ReservationTimeoutTestWorker {
    fn worker_type_id() -> WorkerTypeID {
        WorkerTypeID::new("ReservationTimeoutTestWorker")
    }

    fn new() -> Self {
        Self { configuration: None }
    }

    async fn on_init(&mut self, init_data: MessageData) -> Result<(), WorkerError> {
        self.configuration = Some(init_data.into::<ReservationTimeoutWorkerConfiguration>()?);
        Ok(())
    }

    async fn on_message(&mut self, message: WorkerMessage) -> Result<(), WorkerError> {
        let configuration = self.configuration.as_ref().expect("Worker configuration is missing");
        let message_id = message.message_id.as_str().to_owned();

        // Keep the worker callback blocked until the test releases it.
        if message_id == "BLOCKER" {
            configuration.blocker_started_sender.send(()).map_err(|error| anyhow::anyhow!(error))?;

            configuration.blocker_release.acquire().await.map_err(|error| anyhow::anyhow!("Blocker semaphore acquisition failed: {error}"))?.forget();
        }

        // All test messages use unit data.
        message.message_data.into::<()>()?;

        configuration.received_message_sender.send(message_id).map_err(|error| anyhow::anyhow!(error))?;

        Ok(())
    }

    async fn on_close(&mut self, _close_data: MessageData) -> Result<(), WorkerError> {
        Ok(())
    }
}

/// Runtime handles and observation channels for a test worker.
struct ReservationTimeoutTestContext {
    worker_id: WorkerID,
    sender_id: EntityID,
    blocker_release: Arc<Semaphore>,
    blocker_started_receiver: mpsc::UnboundedReceiver<()>,
    received_message_receiver: mpsc::UnboundedReceiver<String>,
}

/// Create an initialized worker with the requested channel capacities and reservation timeout.
async fn create_test_worker(normal_channel_capacity: usize, priority_channel_capacity: usize, channel_reservation_timeout_ms: u64) -> ReservationTimeoutTestContext {
    MWF::init().unwrap();
    MWF::register_worker_type::<ReservationTimeoutTestWorker>().unwrap();

    let (blocker_started_sender, blocker_started_receiver) = mpsc::unbounded_channel();
    let (received_message_sender, received_message_receiver) = mpsc::unbounded_channel();
    let blocker_release = Arc::new(Semaphore::new(0));

    let worker_configuration = WorkerConfiguration { normal_channel_capacity, priority_channel_capacity, channel_reservation_timeout_ms };

    let parent_id = EntityID::new_external("MAIN");
    let worker_id = MWFWrk::spawn_worker_with_config(&ReservationTimeoutTestWorker::worker_type_id(), &parent_id, &worker_configuration).unwrap();

    let init_data = ReservationTimeoutWorkerConfiguration { blocker_started_sender, blocker_release: blocker_release.clone(), received_message_sender };

    MWFWrk::init_worker(&worker_id, &init_data).await.unwrap();
    MWFWrk::wait_worker_init(&worker_id, Some(TEST_TIMEOUT.as_millis() as u64)).await.unwrap();

    ReservationTimeoutTestContext { worker_id, sender_id: parent_id, blocker_release, blocker_started_receiver, received_message_receiver }
}

/// Send a blocking message and wait until its callback has started.
async fn block_worker(context: &mut ReservationTimeoutTestContext) {
    MWFWrk::send_message(&context.sender_id, &context.worker_id, &"BLOCKER", &()).await.unwrap();

    tokio::time::timeout(TEST_TIMEOUT, context.blocker_started_receiver.recv()).await.expect("Worker did not start the blocking callback").expect("Blocker notification channel closed unexpectedly");
}

/// Receive one worker message and verify its identifier.
async fn assert_received_message(context: &mut ReservationTimeoutTestContext, expected_message_id: &str) {
    let received_message = tokio::time::timeout(TEST_TIMEOUT, context.received_message_receiver.recv()).await.expect("Timed out waiting for a worker message").expect("Worker result channel closed unexpectedly");

    assert_eq!(received_message, expected_message_id);
}

/// Verify that a send operation failed with the expected worker reservation timeout.
fn assert_reservation_timeout(result: Result<(), MWFError>, worker_id: &WorkerID) {
    match result {
        Err(MWFError::Worker_ChannelReservationTimeout { worker_id: actual_worker_id, timeout_ms }) => {
            assert_eq!(&actual_worker_id, worker_id);
            assert_eq!(timeout_ms, RESERVATION_TIMEOUT_MS);
        }
        other => panic!("Expected Worker_ChannelReservationTimeout, got {other:?}"),
    }
}

/// Queue a normal-channel fence after all messages admitted before the check.
///
/// The worker processes priority commands before normal commands, and normal
/// commands in FIFO order. Receiving this fence therefore proves that all
/// previously admitted commands from both channels have been processed.
async fn send_worker_message_fence(context: &ReservationTimeoutTestContext) {
    MWFWrk::send_message(&context.sender_id, &context.worker_id, &"TEST_FENCE", &()).await.unwrap();
}

/// Close the worker after all queued messages have been processed, then close MWF.
async fn finish_test(context: &ReservationTimeoutTestContext) {
    MWFWrk::close_worker(&context.worker_id, &()).await.unwrap();
    MWFWrk::wait_worker_close(&context.worker_id, Some(TEST_TIMEOUT.as_millis() as u64)).await.unwrap();

    MWF::close().unwrap();
}

/// Wait until a future returns Pending, then notify the test.
async fn notify_when_pending<F>(future: F, pending_sender: oneshot::Sender<()>) -> Result<(), MWFError>
where
    F: Future<Output = Result<(), MWFError>>,
{
    tokio::pin!(future);

    let mut pending_sender = Some(pending_sender);

    poll_fn(|context| {
        let result = future.as_mut().poll(context);

        if result.is_pending() {
            if let Some(pending_sender) = pending_sender.take() {
                let _ = pending_sender.send(());
            }
        }

        result
    })
    .await
}

// MWF uses a global runtime instance.
// Integration tests must run serially.
#[tokio::test(flavor = "multi_thread")]
#[serial]
async fn test_single_message_reservation_timeout_on_full_channels() {
    let mut context = create_test_worker(1, 1, RESERVATION_TIMEOUT_MS).await;
    block_worker(&mut context).await;

    // Fill both channels while the worker is blocked inside its callback.
    MWFWrk::send_message(&context.sender_id, &context.worker_id, &"QUEUED_NORMAL", &()).await.unwrap();
    MWFWrk::send_priority_message(&context.sender_id, &context.worker_id, &"QUEUED_PRIORITY", &()).await.unwrap();

    let normal_result = MWFWrk::send_message(&context.sender_id, &context.worker_id, &"TIMED_OUT_NORMAL", &()).await;
    assert_reservation_timeout(normal_result, &context.worker_id);

    let priority_result = MWFWrk::send_priority_message(&context.sender_id, &context.worker_id, &"TIMED_OUT_PRIORITY", &()).await;
    assert_reservation_timeout(priority_result, &context.worker_id);

    let worker_status = MWFWrk::get_worker_status(&context.worker_id).unwrap();
    assert_eq!(worker_status.normal_channel_size, 1);
    assert_eq!(worker_status.priority_channel_size, 1);

    // Release the worker and queue a fence behind all previously admitted normal commands.
    context.blocker_release.add_permits(1);
    send_worker_message_fence(&context).await;

    assert_received_message(&mut context, "BLOCKER").await;
    assert_received_message(&mut context, "QUEUED_PRIORITY").await;
    assert_received_message(&mut context, "QUEUED_NORMAL").await;
    assert_received_message(&mut context, "TEST_FENCE").await;

    finish_test(&context).await;
}

// MWF uses a global runtime instance.
// Integration tests must run serially.
#[tokio::test(flavor = "multi_thread")]
#[serial]
async fn test_batch_message_reservation_timeout_on_full_channels() {
    const CHANNEL_CAPACITY: usize = 2;

    let mut context = create_test_worker(CHANNEL_CAPACITY, CHANNEL_CAPACITY, RESERVATION_TIMEOUT_MS).await;
    block_worker(&mut context).await;

    // Occupy one slot in each channel, leaving insufficient capacity for a two-message batch.
    MWFWrk::send_message(&context.sender_id, &context.worker_id, &"QUEUED_NORMAL", &()).await.unwrap();
    MWFWrk::send_priority_message(&context.sender_id, &context.worker_id, &"QUEUED_PRIORITY", &()).await.unwrap();

    let normal_message_ids = ["TIMED_OUT_NORMAL_1", "TIMED_OUT_NORMAL_2"];
    let normal_message_data = [MessageData::new(&()), MessageData::new(&())];

    let normal_result = MWFWrk::send_messages(&context.sender_id, &context.worker_id, &normal_message_ids, &normal_message_data).await;
    assert_reservation_timeout(normal_result, &context.worker_id);

    // Any capacity reserved while waiting for the complete batch must be released on timeout.
    let worker_status = MWFWrk::get_worker_status(&context.worker_id).unwrap();
    assert_eq!(worker_status.normal_channel_size, 1);
    assert_eq!(worker_status.priority_channel_size, 1);

    let priority_message_ids = ["TIMED_OUT_PRIORITY_1", "TIMED_OUT_PRIORITY_2"];
    let priority_message_data = [MessageData::new(&()), MessageData::new(&())];

    let priority_result = MWFWrk::send_priority_messages(&context.sender_id, &context.worker_id, &priority_message_ids, &priority_message_data).await;
    assert_reservation_timeout(priority_result, &context.worker_id);

    // The priority batch timeout must also release any partially reserved capacity.
    let worker_status = MWFWrk::get_worker_status(&context.worker_id).unwrap();
    assert_eq!(worker_status.normal_channel_size, 1);
    assert_eq!(worker_status.priority_channel_size, 1);

    // Queue a normal-channel fence after the existing normal message, then release the worker.
    // Any partially admitted batch command would be processed before this fence.
    send_worker_message_fence(&context).await;
    context.blocker_release.add_permits(1);

    assert_received_message(&mut context, "BLOCKER").await;
    assert_received_message(&mut context, "QUEUED_PRIORITY").await;
    assert_received_message(&mut context, "QUEUED_NORMAL").await;
    assert_received_message(&mut context, "TEST_FENCE").await;

    finish_test(&context).await;
}

// MWF uses a global runtime instance.
// Integration tests must run serially.
#[tokio::test(flavor = "multi_thread")]
#[serial]
async fn test_close_worker_reservation_timeout_restores_initialized_state() {
    let mut context = create_test_worker(1, 1, RESERVATION_TIMEOUT_MS).await;
    block_worker(&mut context).await;

    // Fill the normal channel so close_worker() cannot reserve capacity.
    MWFWrk::send_message(&context.sender_id, &context.worker_id, &"QUEUED_BEFORE_CLOSE", &()).await.unwrap();

    let close_result = MWFWrk::close_worker(&context.worker_id, &()).await;
    assert_reservation_timeout(close_result, &context.worker_id);

    // A failed close request must restore the worker to Initialized.
    let worker_status = MWFWrk::get_worker_status(&context.worker_id).unwrap();
    assert_eq!(worker_status.worker_state, WorkerState::Initialized);
    assert_eq!(worker_status.normal_channel_size, 1);

    // The worker must remain usable after the failed close request.
    context.blocker_release.add_permits(1);

    assert_received_message(&mut context, "BLOCKER").await;
    assert_received_message(&mut context, "QUEUED_BEFORE_CLOSE").await;

    MWFWrk::send_message(&context.sender_id, &context.worker_id, &"MESSAGE_AFTER_CLOSE_TIMEOUT", &()).await.unwrap();
    assert_received_message(&mut context, "MESSAGE_AFTER_CLOSE_TIMEOUT").await;
    finish_test(&context).await;
}

// MWF uses a global runtime instance.
// Integration tests must run serially.
#[tokio::test(flavor = "multi_thread")]
#[serial]
async fn test_cancelled_close_worker_restores_initialized_state() {
    let mut context = create_test_worker(1, 1, RESERVATION_TIMEOUT_MS).await;
    block_worker(&mut context).await;

    // Fill the normal channel so close_worker() remains pending during reservation.
    MWFWrk::send_message(&context.sender_id, &context.worker_id, &"QUEUED_BEFORE_CANCEL", &()).await.unwrap();

    let (pending_sender, pending_receiver) = oneshot::channel();
    let worker_id = context.worker_id.clone();

    let close_task = tokio::spawn(async move { notify_when_pending(MWFWrk::close_worker(&worker_id, &()), pending_sender).await });

    tokio::time::timeout(TEST_TIMEOUT, pending_receiver).await.expect("close_worker() did not wait for channel capacity").expect("close_worker() task terminated before becoming pending");

    // The worker must enter Closing while the close request waits for channel capacity.
    let worker_status = MWFWrk::get_worker_status(&context.worker_id).unwrap();
    assert_eq!(worker_status.worker_state, WorkerState::Closing);

    // Cancel close_worker() while it is waiting for channel capacity.
    close_task.abort();
    let close_task_result = close_task.await;
    assert!(matches!(close_task_result, Err(error) if error.is_cancelled()));

    // The cancellation guard must restore the worker state.
    let worker_status = MWFWrk::get_worker_status(&context.worker_id).unwrap();
    assert_eq!(worker_status.worker_state, WorkerState::Initialized);

    // Verify that the worker remains usable after cancellation.
    context.blocker_release.add_permits(1);

    assert_received_message(&mut context, "BLOCKER").await;
    assert_received_message(&mut context, "QUEUED_BEFORE_CANCEL").await;

    MWFWrk::send_message(&context.sender_id, &context.worker_id, &"MESSAGE_AFTER_CANCEL", &()).await.unwrap();
    assert_received_message(&mut context, "MESSAGE_AFTER_CANCEL").await;

    finish_test(&context).await;
}
