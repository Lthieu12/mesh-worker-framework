//! Integration tests for batched worker message sending.
//!
//! Test scenarios:
//!
//! - `test_send_messages_validation`:
//!   - Verify that send_messages() and send_priority_messages() reject mismatched collection sizes.
//!   - Verify that empty batches are accepted without checking worker registration.
//!   - Verify that empty batches do not admit any messages.
//!   - Verify that invalid message IDs reject the entire batch without admitting any messages.
//!
//! - `test_send_messages_heterogeneous_data`:
//!   - Send a batch containing different application-defined data types.
//!   - Verify that each message data is correctly recovered using MessageData::into().
//!   - Verify that Arc payloads remain shared without deep copies.
//!   - Verify that messages are processed in their original batch order.
//!
//! - `test_send_messages_concurrent_with_individual_messages`:
//!   - Block a worker while concurrently sending normal and priority batches and individual messages.
//!   - Verify that priority messages are processed before normal messages.
//!   - Verify that the original order within each batch is preserved.
//!   - Verify that individual messages can be interleaved with batches without breaking batch ordering.
//!
//! - `test_send_messages_waits_for_full_batch_capacity`:
//!   - Verify that batches exceeding the maximum normal or priority channel capacity are rejected.
//!   - Verify that no message is admitted when insufficient channel capacity is available.
//!   - Verify that normal and priority batches wait until all required slots are simultaneously available.
//!   - Verify that all messages are admitted together and retain their original order.
//!
//! - `test_send_messages_rejected_when_worker_closes_while_waiting`:
//!   - Start a batch send while the normal channel has insufficient capacity.
//!   - Request worker shutdown while the batch is waiting for capacity.
//!   - Verify that the batch is rejected after the worker enters the Closing state.
//!   - Verify that no message from the batch is processed.
//!
//! - `test_send_messages_continues_after_callback_failure`:
//!   - Send a batch containing a message that intentionally fails during its callback.
//!   - Verify that the callback failure is recorded by MWFErr.
//!   - Verify that subsequent messages in the batch are still processed.
//!
//! - `test_send_messages_cancellation_releases_reserved_capacity`:
//!   - Cancel normal and priority batch sends while waiting for channel capacity.
//!   - Verify that cancellation releases partially reserved channel capacity.
//!   - Verify that subsequent individual sends can use the released capacity.
//!   - Verify that no message from either cancelled batch is processed.

use serial_test::serial;

use async_trait::async_trait;
use std::future::{Future, poll_fn};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;
use tokio::sync::{Semaphore, mpsc, oneshot};

use mwf::*;

use dev_support::dev_helper::*;
use dev_support::simulation_worker::{SimulationBehavior, SimulationWorker, SimulationWorkerConfig};

/// Configuration of the worker used to test batched message transport.
#[derive(Clone)]
struct MessageBatchTestWorkerConfig {
    result_sender: mpsc::UnboundedSender<String>,
    blocker_started_sender: mpsc::UnboundedSender<()>,
    blocker_release: Arc<Semaphore>,
    shared_payload: Arc<Vec<u8>>,
}

/// Payload used to verify heterogeneous message data.
#[derive(Clone)]
struct MessageBatchTestPayload {
    sequence: u32,
    label: String,
}

/// Test data tracking the number of times it is cloned.
struct CloneTrackingData {
    clone_count: Arc<AtomicUsize>,
}

impl Clone for CloneTrackingData {
    fn clone(&self) -> Self {
        self.clone_count.fetch_add(1, Ordering::SeqCst);

        Self { clone_count: self.clone_count.clone() }
    }
}

/// Worker used to test heterogeneous data and concurrent batch admissions.
struct MessageBatchTestWorker {
    configuration: Option<MessageBatchTestWorkerConfig>,
}

#[async_trait]
impl Worker for MessageBatchTestWorker {
    fn worker_type_id() -> WorkerTypeID {
        WorkerTypeID::new("MessageBatchTestWorker")
    }

    fn new() -> Self {
        Self { configuration: None }
    }

    async fn on_init(&mut self, init_data: MessageData) -> Result<(), WorkerError> {
        self.configuration = Some(init_data.into::<MessageBatchTestWorkerConfig>()?);
        Ok(())
    }

    async fn on_message(&mut self, message: WorkerMessage) -> Result<(), WorkerError> {
        let configuration = self.configuration.as_ref().expect("Worker configuration is missing");
        let message_id = message.message_id.as_str().to_owned();
        let is_failure_message = message_id == "DATA_FAILURE";

        // Block the worker until the test explicitly releases it.
        let received_data = match message_id.as_str() {
            "BLOCKER" => {
                configuration.blocker_started_sender.send(()).map_err(|error| anyhow::anyhow!("{error}"))?;

                configuration.blocker_release.acquire().await.map_err(|error| anyhow::anyhow!("Blocker semaphore acquisition failed: {error}"))?.forget();

                "BLOCKER".to_owned()
            }

            // Retrieve heterogeneous message data using its concrete type.
            "DATA_STRING" => {
                let value = message.message_data.into::<String>()?;
                format!("DATA_STRING:{value}")
            }

            "DATA_NUMBER" => {
                let value = message.message_data.into::<u32>()?;
                format!("DATA_NUMBER:{value}")
            }

            "DATA_STRUCT" => {
                let value = message.message_data.into::<MessageBatchTestPayload>()?;
                format!("DATA_STRUCT:{}:{}", value.sequence, value.label)
            }

            "DATA_ARC" => {
                let value = message.message_data.into::<Arc<Vec<u8>>>()?;
                let shared = Arc::ptr_eq(&value, &configuration.shared_payload);
                format!("DATA_ARC:{shared}:{}", value.len())
            }

            // Concurrent-send test messages use unit data.
            _ => {
                message.message_data.into::<()>()?;
                message_id
            }
        };

        configuration.result_sender.send(received_data).map_err(|error| anyhow::anyhow!("Failed to report received message: {error}"))?;

        // Simulate a callback failure after reporting that the message was received.
        if is_failure_message {
            return Err(anyhow::anyhow!("Intentional message callback failure"));
        }

        Ok(())
    }

    async fn on_close(&mut self, _close_data: MessageData) -> Result<(), WorkerError> {
        Ok(())
    }
}

/// Wait until a send operation becomes pending before allowing it to complete.
async fn wait_for_pending_send<F>(send_future: F, pending_sender: oneshot::Sender<()>) -> Result<(), MWFError>
where
    F: Future<Output = Result<(), MWFError>>,
{
    tokio::pin!(send_future);

    let mut pending_sender = Some(pending_sender);

    poll_fn(|context| {
        let result = send_future.as_mut().poll(context);

        // Notify the test when the send operation first becomes pending.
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
async fn test_send_messages_validation() {
    MWF::init().unwrap();

    MWF::register_worker_type::<SimulationWorker>().unwrap();

    let worker_id = MWFWrk::spawn_worker(&SimulationWorker::worker_type_id(), &EntityID::new_external("MAIN")).unwrap();

    let configuration = SimulationWorkerConfig { init_delay_ms: 0, close_delay_ms: 0, simulation_behavior: SimulationBehavior::DoNothing, wait_children_close: false, wait_children_close_timeout_ms: None };

    MWFWrk::init_worker(&worker_id, &configuration).await.unwrap();
    MWFWrk::wait_worker_init(&worker_id, Some(1000)).await.unwrap();

    let sender_id = EntityID::new_external("MAIN");

    // Verify that normal message batches reject mismatched collection sizes.
    let message_ids = ["MESSAGE_1", "MESSAGE_2"];
    let message_data = [MessageData::new(&())];

    let result = MWFWrk::send_messages(&sender_id, &worker_id, &message_ids, &message_data).await;

    assert!(matches!(result, Err(MWFError::Messages_DataCountMismatch { message_id_count: 2, message_data_count: 1 })));

    // Verify that priority message batches reject mismatched collection sizes.
    let result = MWFWrk::send_priority_messages(&sender_id, &worker_id, &message_ids, &message_data).await;

    assert!(matches!(result, Err(MWFError::Messages_DataCountMismatch { message_id_count: 2, message_data_count: 1 })));

    // A batch containing an invalid message ID must be rejected entirely.
    let invalid_message_ids = ["VALID_MESSAGE", ""];
    let invalid_message_data = [MessageData::new(&()), MessageData::new(&())];

    // Verify normal batch rejection.
    let result = MWFWrk::send_messages(&sender_id, &worker_id, &invalid_message_ids, &invalid_message_data).await;

    assert!(matches!(result, Err(MWFError::Message_Invalid { .. })));

    // Verify priority batch rejection.
    let result = MWFWrk::send_priority_messages(&sender_id, &worker_id, &invalid_message_ids, &invalid_message_data).await;

    assert!(matches!(result, Err(MWFError::Message_Invalid { .. })));

    // Neither channel must contain an admitted message.
    let worker_status = MWFWrk::get_worker_status(&worker_id).unwrap();

    assert_eq!(worker_status.normal_channel_size, 0);
    assert_eq!(worker_status.priority_channel_size, 0);

    // Empty batches must succeed without sending anything.
    let empty_message_ids: [&str; 0] = [];
    let empty_message_data: [MessageData; 0] = [];

    MWFWrk::send_messages(&sender_id, &worker_id, &empty_message_ids, &empty_message_data).await.unwrap();

    MWFWrk::send_priority_messages(&sender_id, &worker_id, &empty_message_ids, &empty_message_data).await.unwrap();

    // Empty batches must not require the sender or receiver workers to be registered.
    let unregistered_sender_id = EntityID::new_worker(WorkerID::new("UNREGISTERED_SENDER"));
    let unregistered_receiver_id = WorkerID::new("UNREGISTERED_RECEIVER");

    // Verify normal and priority batches with an unregistered sender.
    MWFWrk::send_messages(&unregistered_sender_id, &worker_id, &empty_message_ids, &empty_message_data).await.unwrap();

    MWFWrk::send_priority_messages(&unregistered_sender_id, &worker_id, &empty_message_ids, &empty_message_data).await.unwrap();

    // Verify normal and priority batches with an unregistered receiver.
    MWFWrk::send_messages(&sender_id, &unregistered_receiver_id, &empty_message_ids, &empty_message_data).await.unwrap();

    MWFWrk::send_priority_messages(&sender_id, &unregistered_receiver_id, &empty_message_ids, &empty_message_data).await.unwrap();

    // Verify that no messages were admitted to either channel.
    let worker_status = MWFWrk::get_worker_status(&worker_id).unwrap();

    assert_eq!(worker_status.normal_channel_size, 0);
    assert_eq!(worker_status.priority_channel_size, 0);

    MWFWrk::close_worker(&worker_id, &()).await.unwrap();
    MWFWrk::wait_worker_close(&worker_id, Some(1000)).await.unwrap();

    MWF::close().unwrap();
}

// MWF uses a global runtime instance.
// Integration tests must run serially.
#[tokio::test(flavor = "multi_thread")]
#[serial]
async fn test_send_messages_heterogeneous_data() {
    MWF::init().unwrap();

    MWF::register_worker_type::<MessageBatchTestWorker>().unwrap();

    let (result_sender, mut result_receiver) = mpsc::unbounded_channel();
    let (blocker_started_sender, _blocker_started_receiver) = mpsc::unbounded_channel();
    let blocker_release = Arc::new(Semaphore::new(0));
    let shared_payload = Arc::new(vec![1, 2, 3, 4, 5]);

    let configuration = MessageBatchTestWorkerConfig { result_sender, blocker_started_sender, blocker_release, shared_payload: shared_payload.clone() };

    let worker_id = MWFWrk::spawn_worker(&MessageBatchTestWorker::worker_type_id(), &EntityID::new_external("MAIN")).unwrap();

    MWFWrk::init_worker(&worker_id, &configuration).await.unwrap();
    MWFWrk::wait_worker_init(&worker_id, Some(1000)).await.unwrap();

    let sender_id = EntityID::new_external("MAIN");

    // Prepare messages containing different Rust data types.
    let message_ids = ["DATA_STRING", "DATA_NUMBER", "DATA_STRUCT", "DATA_ARC"];

    let message_data = [MessageData::new(&String::from("Hello MWF")), MessageData::new(&42_u32), MessageData::new(&MessageBatchTestPayload { sequence: 17, label: "Payload".to_owned() }), MessageData::new(&shared_payload)];

    // Send all heterogeneous messages in a single batch.
    MWFWrk::send_messages(&sender_id, &worker_id, &message_ids, &message_data).await.unwrap();

    // Retrieve the results in the expected FIFO order.
    let mut received_messages = Vec::new();

    for _ in 0..message_ids.len() {
        let received_data = tokio::time::timeout(Duration::from_secs(2), result_receiver.recv()).await.expect("Timed out waiting for a worker message").expect("Worker result channel closed unexpectedly");

        received_messages.push(received_data);
    }

    assert_eq!(received_messages, vec!["DATA_STRING:Hello MWF", "DATA_NUMBER:42", "DATA_STRUCT:17:Payload", "DATA_ARC:true:5",]);

    MWFWrk::close_worker(&worker_id, &()).await.unwrap();
    MWFWrk::wait_worker_close(&worker_id, Some(1000)).await.unwrap();

    MWF::close().unwrap();
}

// MWF uses a global runtime instance.
// Integration tests must run serially.
#[tokio::test(flavor = "multi_thread")]
#[serial]
async fn test_send_messages_concurrent_with_individual_messages() {
    MWF::init().unwrap();

    MWF::register_worker_type::<MessageBatchTestWorker>().unwrap();

    MWFLog::set_log_mode(LogMode::LogAll, None).unwrap();

    let (result_sender, mut result_receiver) = mpsc::unbounded_channel();
    let (blocker_started_sender, mut blocker_started_receiver) = mpsc::unbounded_channel();

    let blocker_release = Arc::new(Semaphore::new(0));
    let shared_payload = Arc::new(Vec::new());

    let configuration = MessageBatchTestWorkerConfig { result_sender, blocker_started_sender, blocker_release: blocker_release.clone(), shared_payload };

    let worker_id = MWFWrk::spawn_worker(&MessageBatchTestWorker::worker_type_id(), &EntityID::new_external("MAIN")).unwrap();

    MWFWrk::init_worker(&worker_id, &configuration).await.unwrap();
    MWFWrk::wait_worker_init(&worker_id, Some(1000)).await.unwrap();

    let sender_id = EntityID::new_external("MAIN");

    // Start a blocking message.
    MWFWrk::send_message(&sender_id, &worker_id, &"BLOCKER", &()).await.unwrap();

    // Wait until the worker is actually blocked inside its callback.
    tokio::time::timeout(Duration::from_secs(2), blocker_started_receiver.recv()).await.expect("Worker did not start processing BLOCKER").expect("Blocker notification channel closed unexpectedly");

    // Prepare the normal batch.
    let normal_batch_ids = vec!["NORMAL_BATCH_1", "NORMAL_BATCH_2"];
    let normal_batch_data = vec![MessageData::new(&()), MessageData::new(&())];

    let normal_batch_sender_id = sender_id.clone();
    let normal_batch_worker_id = worker_id.clone();

    // Prepare the normal individual message.
    let normal_single_sender_id = sender_id.clone();
    let normal_single_worker_id = worker_id.clone();

    // Prepare the priority batch.
    let priority_batch_ids = vec!["PRIORITY_BATCH_1", "PRIORITY_BATCH_2"];
    let priority_batch_data = vec![MessageData::new(&()), MessageData::new(&())];

    let priority_batch_sender_id = sender_id.clone();
    let priority_batch_worker_id = worker_id.clone();

    // Prepare the priority individual message.
    let priority_single_sender_id = sender_id.clone();
    let priority_single_worker_id = worker_id.clone();

    // Start all four send operations concurrently.
    let normal_batch_task = tokio::spawn(async move { MWFWrk::send_messages(&normal_batch_sender_id, &normal_batch_worker_id, &normal_batch_ids, &normal_batch_data).await });

    let normal_single_task = tokio::spawn(async move { MWFWrk::send_message(&normal_single_sender_id, &normal_single_worker_id, &"NORMAL_SINGLE", &()).await });

    let priority_batch_task = tokio::spawn(async move { MWFWrk::send_priority_messages(&priority_batch_sender_id, &priority_batch_worker_id, &priority_batch_ids, &priority_batch_data).await });

    let priority_single_task = tokio::spawn(async move { MWFWrk::send_priority_message(&priority_single_sender_id, &priority_single_worker_id, &"PRIORITY_SINGLE", &()).await });

    // Wait until all four send operations have completed.
    let (normal_batch_result, normal_single_result, priority_batch_result, priority_single_result) = tokio::join!(normal_batch_task, normal_single_task, priority_batch_task, priority_single_task);

    normal_batch_result.expect("Normal batch task panicked").unwrap();
    normal_single_result.expect("Normal individual send task panicked").unwrap();
    priority_batch_result.expect("Priority batch task panicked").unwrap();
    priority_single_result.expect("Priority individual send task panicked").unwrap();

    // The worker is still blocked, so all six messages must be waiting in their respective channels.
    let worker_status = MWFWrk::get_worker_status(&worker_id).unwrap();

    assert_eq!(worker_status.normal_channel_size, 3);
    assert_eq!(worker_status.priority_channel_size, 3);

    // Release the worker.
    blocker_release.add_permits(1);

    // Collect the results of BLOCKER and the six messages.
    let mut received_messages = Vec::with_capacity(7);

    for _ in 0..7 {
        let received_data = tokio::time::timeout(Duration::from_secs(2), result_receiver.recv()).await.expect("Timed out waiting for a worker message").expect("Worker result channel closed unexpectedly");

        received_messages.push(received_data);
    }

    // BLOCKER must always be processed first.
    assert_eq!(received_messages[0], "BLOCKER");

    let priority_messages = &received_messages[1..4];
    let normal_messages = &received_messages[4..7];

    // Verify that all priority messages are processed before normal messages.
    let mut actual_priority_ids = priority_messages.to_vec();
    actual_priority_ids.sort_unstable();

    let mut expected_priority_ids = vec!["PRIORITY_BATCH_1".to_owned(), "PRIORITY_BATCH_2".to_owned(), "PRIORITY_SINGLE".to_owned()];
    expected_priority_ids.sort_unstable();

    assert_eq!(actual_priority_ids, expected_priority_ids);

    // The priority batch must retain its original internal order.
    assert!(priority_messages.windows(2).any(|window| window[0] == "PRIORITY_BATCH_1" && window[1] == "PRIORITY_BATCH_2"), "Priority batch messages were not processed consecutively in their original order: {priority_messages:?}");

    // Verify that all normal messages are processed after priority messages.
    let mut actual_normal_ids = normal_messages.to_vec();
    actual_normal_ids.sort_unstable();

    let mut expected_normal_ids = vec!["NORMAL_BATCH_1".to_owned(), "NORMAL_BATCH_2".to_owned(), "NORMAL_SINGLE".to_owned()];
    expected_normal_ids.sort_unstable();

    assert_eq!(actual_normal_ids, expected_normal_ids);

    // The normal batch must retain its original internal order.
    assert!(normal_messages.windows(2).any(|window| window[0] == "NORMAL_BATCH_1" && window[1] == "NORMAL_BATCH_2"), "Normal batch messages were not processed consecutively in their original order: {normal_messages:?}");

    print_log_list().await;

    MWFWrk::close_worker(&worker_id, &()).await.unwrap();
    MWFWrk::wait_worker_close(&worker_id, Some(1000)).await.unwrap();

    MWF::close().unwrap();
}

// MWF uses a global runtime instance.
// Integration tests must run serially.
#[tokio::test(flavor = "multi_thread")]
#[serial]
async fn test_send_messages_waits_for_full_batch_capacity() {
    const CHANNEL_CAPACITY: usize = 2;

    let configuration = MWFConfiguration { worker_default_configuration: WorkerDefaultConfiguration { normal_channel_capacity: CHANNEL_CAPACITY, priority_channel_capacity: CHANNEL_CAPACITY, ..Default::default() }, log_file_path: None, ..Default::default() };

    MWF::init_with_configuration(configuration).unwrap();
    MWF::register_worker_type::<MessageBatchTestWorker>().unwrap();

    let (result_sender, mut result_receiver) = mpsc::unbounded_channel();
    let (blocker_started_sender, mut blocker_started_receiver) = mpsc::unbounded_channel();

    let blocker_release = Arc::new(Semaphore::new(0));

    let configuration = MessageBatchTestWorkerConfig { result_sender, blocker_started_sender, blocker_release: blocker_release.clone(), shared_payload: Arc::new(Vec::new()) };

    let worker_id = MWFWrk::spawn_worker(&MessageBatchTestWorker::worker_type_id(), &EntityID::new_external("MAIN")).unwrap();

    MWFWrk::init_worker(&worker_id, &configuration).await.unwrap();
    MWFWrk::wait_worker_init(&worker_id, Some(1000)).await.unwrap();

    let sender_id = EntityID::new_external("MAIN");

    // Start the first blocking message.
    MWFWrk::send_message(&sender_id, &worker_id, &"BLOCKER", &()).await.unwrap();

    tokio::time::timeout(Duration::from_secs(2), blocker_started_receiver.recv()).await.expect("Worker did not start the first blocking callback").expect("Blocker notification channel closed unexpectedly");

    // Queue a second blocking message in the normal channel.
    MWFWrk::send_message(&sender_id, &worker_id, &"BLOCKER", &()).await.unwrap();

    assert_eq!(MWFWrk::get_worker_status(&worker_id).unwrap().normal_channel_size, 1);

    // A batch exceeding the maximum normal channel capacity must be rejected immediately.
    let oversized_ids = ["OVERSIZED_NORMAL_1", "OVERSIZED_NORMAL_2", "OVERSIZED_NORMAL_3"];

    let clone_count = Arc::new(AtomicUsize::new(0));
    let clone_tracking_data = CloneTrackingData { clone_count: clone_count.clone() };

    let oversized_data = [MessageData::new(&clone_tracking_data), MessageData::new(&clone_tracking_data), MessageData::new(&clone_tracking_data)];

    // Store the clone count after constructing the MessageData containers.
    let initial_clone_count = clone_count.load(Ordering::SeqCst);

    let oversized_result = MWFWrk::send_messages(&sender_id, &worker_id, &oversized_ids, &oversized_data).await;

    assert!(matches!(oversized_result, Err(MWFError::Messages_ExceedsChannelCapacity { message_count: 3, channel_capacity: CHANNEL_CAPACITY })));

    // Rejecting an oversized batch must not clone its message data.
    assert_eq!(clone_count.load(Ordering::SeqCst), initial_clone_count);

    assert_eq!(MWFWrk::get_worker_status(&worker_id).unwrap().normal_channel_size, 1);

    // Start a normal batch of two messages while only one channel slot is available.
    let (normal_pending_sender, normal_pending_receiver) = oneshot::channel();

    let normal_sender_id = sender_id.clone();
    let normal_receiver_id = worker_id.clone();

    let normal_batch_task = tokio::spawn(async move {
        let message_ids = ["NORMAL_BATCH_1", "NORMAL_BATCH_2"];
        let message_data = [MessageData::new(&()), MessageData::new(&())];

        wait_for_pending_send(MWFWrk::send_messages(&normal_sender_id, &normal_receiver_id, &message_ids, &message_data), normal_pending_sender).await
    });

    tokio::time::timeout(Duration::from_secs(2), normal_pending_receiver).await.expect("Normal batch did not wait for channel capacity").expect("Normal batch task terminated before waiting");

    // The pending batch may reserve currently available channel capacity,
    // but no messages are admitted until all required permits are available.
    assert_eq!(MWFWrk::get_worker_status(&worker_id).unwrap().normal_channel_size, 2);

    // The batch must still be waiting for the remaining capacity.
    assert!(!normal_batch_task.is_finished());

    // Release the first callback. The second blocking message is now received.
    blocker_release.add_permits(1);

    tokio::time::timeout(Duration::from_secs(2), blocker_started_receiver.recv()).await.expect("Worker did not start the second blocking callback").expect("Blocker notification channel closed unexpectedly");

    // The normal batch must now be admitted in full.
    tokio::time::timeout(Duration::from_secs(2), normal_batch_task).await.expect("Normal batch did not complete after sufficient capacity became available").expect("Normal batch task panicked").unwrap();

    assert_eq!(MWFWrk::get_worker_status(&worker_id).unwrap().normal_channel_size, 2);

    // Queue a blocking message in the priority channel.
    MWFWrk::send_priority_message(&sender_id, &worker_id, &"BLOCKER", &()).await.unwrap();

    assert_eq!(MWFWrk::get_worker_status(&worker_id).unwrap().priority_channel_size, 1);

    // A batch exceeding the maximum priority channel capacity must also be rejected.
    let oversized_priority_result = MWFWrk::send_priority_messages(&sender_id, &worker_id, &oversized_ids, &oversized_data).await;

    assert!(matches!(oversized_priority_result, Err(MWFError::Messages_ExceedsChannelCapacity { message_count: 3, channel_capacity: CHANNEL_CAPACITY })));

    // Rejecting an oversized priority batch must not clone its message data.
    assert_eq!(clone_count.load(Ordering::SeqCst), initial_clone_count);

    assert_eq!(MWFWrk::get_worker_status(&worker_id).unwrap().priority_channel_size, 1);

    // Start a priority batch of two messages while only one channel slot is available.
    let (priority_pending_sender, priority_pending_receiver) = oneshot::channel();

    let priority_sender_id = sender_id.clone();
    let priority_receiver_id = worker_id.clone();

    let priority_batch_task = tokio::spawn(async move {
        let message_ids = ["PRIORITY_BATCH_1", "PRIORITY_BATCH_2"];
        let message_data = [MessageData::new(&()), MessageData::new(&())];

        wait_for_pending_send(MWFWrk::send_priority_messages(&priority_sender_id, &priority_receiver_id, &message_ids, &message_data), priority_pending_sender).await
    });

    tokio::time::timeout(Duration::from_secs(2), priority_pending_receiver).await.expect("Priority batch did not wait for channel capacity").expect("Priority batch task terminated before waiting");

    // The pending batch may reserve currently available channel capacity,
    // but no messages are admitted until all required permits are available.
    assert_eq!(MWFWrk::get_worker_status(&worker_id).unwrap().priority_channel_size, 2);

    // The batch must still be waiting for the remaining capacity.
    assert!(!priority_batch_task.is_finished());

    // Release the second callback. The priority blocking message is now received.
    blocker_release.add_permits(1);

    tokio::time::timeout(Duration::from_secs(2), blocker_started_receiver.recv()).await.expect("Worker did not start the third blocking callback").expect("Blocker notification channel closed unexpectedly");

    // The priority batch must now be admitted in full.
    tokio::time::timeout(Duration::from_secs(2), priority_batch_task).await.expect("Priority batch did not complete after sufficient capacity became available").expect("Priority batch task panicked").unwrap();

    assert_eq!(MWFWrk::get_worker_status(&worker_id).unwrap().priority_channel_size, 2);

    // Release the last blocking callback.
    blocker_release.add_permits(1);

    // Collect the results of the three blocking messages and four batch messages.
    let mut received_messages = Vec::with_capacity(7);

    for _ in 0..7 {
        let received_data = tokio::time::timeout(Duration::from_secs(2), result_receiver.recv()).await.expect("Timed out waiting for a worker message").expect("Worker result channel closed unexpectedly");

        received_messages.push(received_data);
    }

    // Blocking callbacks must have completed before the two batches.
    assert_eq!(received_messages, vec!["BLOCKER", "BLOCKER", "BLOCKER", "PRIORITY_BATCH_1", "PRIORITY_BATCH_2", "NORMAL_BATCH_1", "NORMAL_BATCH_2",]);

    MWFWrk::close_worker(&worker_id, &()).await.unwrap();
    MWFWrk::wait_worker_close(&worker_id, Some(1000)).await.unwrap();

    MWF::close().unwrap();
}

// MWF uses a global runtime instance.
// Integration tests must run serially.
#[tokio::test(flavor = "multi_thread")]
#[serial]
async fn test_send_messages_rejected_when_worker_closes_while_waiting() {
    const CHANNEL_CAPACITY: usize = 2;

    let configuration = MWFConfiguration { worker_default_configuration: WorkerDefaultConfiguration { normal_channel_capacity: CHANNEL_CAPACITY, priority_channel_capacity: CHANNEL_CAPACITY, ..Default::default() }, ..Default::default() };

    MWF::init_with_configuration(configuration).unwrap();
    MWF::register_worker_type::<MessageBatchTestWorker>().unwrap();

    let (result_sender, mut result_receiver) = mpsc::unbounded_channel();
    let (blocker_started_sender, mut blocker_started_receiver) = mpsc::unbounded_channel();

    let blocker_release = Arc::new(Semaphore::new(0));

    let configuration = MessageBatchTestWorkerConfig { result_sender, blocker_started_sender, blocker_release: blocker_release.clone(), shared_payload: Arc::new(Vec::new()) };

    let worker_id = MWFWrk::spawn_worker(&MessageBatchTestWorker::worker_type_id(), &EntityID::new_external("MAIN")).unwrap();

    MWFWrk::init_worker(&worker_id, &configuration).await.unwrap();
    MWFWrk::wait_worker_init(&worker_id, Some(1000)).await.unwrap();

    let sender_id = EntityID::new_external("MAIN");

    // Block the worker inside its message callback.
    MWFWrk::send_message(&sender_id, &worker_id, &"BLOCKER", &()).await.unwrap();

    tokio::time::timeout(Duration::from_secs(2), blocker_started_receiver.recv()).await.expect("Worker did not start the blocking callback").expect("Blocker notification channel closed unexpectedly");

    // Fill the normal channel while the worker remains blocked.
    MWFWrk::send_message(&sender_id, &worker_id, &"QUEUED_1", &()).await.unwrap();
    MWFWrk::send_message(&sender_id, &worker_id, &"QUEUED_2", &()).await.unwrap();

    assert_eq!(MWFWrk::get_worker_status(&worker_id).unwrap().normal_channel_size, CHANNEL_CAPACITY);

    // Request a batch larger than the currently available channel capacity.
    let (batch_pending_sender, batch_pending_receiver) = oneshot::channel();

    let batch_sender_id = sender_id.clone();
    let batch_worker_id = worker_id.clone();

    let batch_task = tokio::spawn(async move {
        let message_ids = ["BATCH_1", "BATCH_2"];
        let message_data = [MessageData::new(&()), MessageData::new(&())];

        wait_for_pending_send(MWFWrk::send_messages(&batch_sender_id, &batch_worker_id, &message_ids, &message_data), batch_pending_sender).await
    });

    tokio::time::timeout(Duration::from_secs(2), batch_pending_receiver).await.expect("Batch did not wait for channel capacity").expect("Batch task terminated before waiting");

    assert_eq!(MWFWrk::get_worker_status(&worker_id).unwrap().normal_channel_size, CHANNEL_CAPACITY);

    // Request worker shutdown while the batch is waiting for capacity.
    let (close_pending_sender, close_pending_receiver) = oneshot::channel();

    let close_worker_id = worker_id.clone();

    let close_task = tokio::spawn(async move { wait_for_pending_send(MWFWrk::close_worker(&close_worker_id, &()), close_pending_sender).await });

    tokio::time::timeout(Duration::from_secs(2), close_pending_receiver).await.expect("Worker close did not wait for normal channel capacity").expect("Worker close task terminated before waiting");

    // The worker is now Closing. Allow it to consume queued commands.
    blocker_release.add_permits(1);

    // The batch reservation can now complete, but state revalidation must reject admission.
    let batch_result = tokio::time::timeout(Duration::from_secs(2), batch_task).await.expect("Batch task did not complete after channel capacity became available").expect("Batch task panicked");

    assert!(matches!(batch_result, Err(MWFError::Worker_NotInitialized)));

    // Wait until the Close command has been admitted.
    tokio::time::timeout(Duration::from_secs(2), close_task).await.expect("Worker close request did not complete").expect("Worker close task panicked").unwrap();

    MWFWrk::wait_worker_close(&worker_id, Some(2000)).await.unwrap();

    // Only the original blocking message and the two previously queued messages were processed.
    let mut received_messages = Vec::new();

    for _ in 0..3 {
        received_messages.push(tokio::time::timeout(Duration::from_secs(2), result_receiver.recv()).await.expect("Timed out waiting for a worker message").expect("Worker result channel closed unexpectedly"));
    }

    assert_eq!(received_messages, vec!["BLOCKER", "QUEUED_1", "QUEUED_2"]);

    // No message belonging to the rejected batch was processed.
    assert!(matches!(result_receiver.try_recv(), Err(mpsc::error::TryRecvError::Empty)), "An unexpected message from the rejected batch was processed");

    MWF::close().unwrap();
}

// MWF uses a global runtime instance.
// Integration tests must run serially.
#[tokio::test(flavor = "multi_thread")]
#[serial]
async fn test_send_messages_continues_after_callback_failure() {
    MWF::init().unwrap();
    MWF::register_worker_type::<MessageBatchTestWorker>().unwrap();

    let (result_sender, mut result_receiver) = mpsc::unbounded_channel();
    let (blocker_started_sender, _blocker_started_receiver) = mpsc::unbounded_channel();

    let configuration = MessageBatchTestWorkerConfig { result_sender, blocker_started_sender, blocker_release: Arc::new(Semaphore::new(0)), shared_payload: Arc::new(Vec::new()) };

    let worker_id = MWFWrk::spawn_worker(&MessageBatchTestWorker::worker_type_id(), &EntityID::new_external("MAIN")).unwrap();

    MWFWrk::init_worker(&worker_id, &configuration).await.unwrap();
    MWFWrk::wait_worker_init(&worker_id, Some(1000)).await.unwrap();

    let sender_id = EntityID::new_external("MAIN");

    let message_ids = ["DATA_BEFORE_FAILURE", "DATA_FAILURE", "DATA_AFTER_FAILURE"];
    let message_data = [MessageData::new(&()), MessageData::new(&()), MessageData::new(&())];

    // Admit the complete batch.
    MWFWrk::send_messages(&sender_id, &worker_id, &message_ids, &message_data).await.unwrap();

    // Collect the results of all three callbacks.
    let mut received_messages = Vec::new();

    for _ in 0..3 {
        let received_data = tokio::time::timeout(Duration::from_secs(2), result_receiver.recv()).await.expect("Timed out waiting for a worker message").expect("Worker result channel closed unexpectedly");

        received_messages.push(received_data);
    }

    // All messages must be processed in their original order.
    assert_eq!(received_messages, vec!["DATA_BEFORE_FAILURE", "DATA_FAILURE", "DATA_AFTER_FAILURE",]);

    // Verify that the callback failure was recorded by MWFErr.
    let error_list = MWFErr::wait_error(None).await.unwrap().expect("Expected the callback failure to be recorded");

    assert!(!error_list.error_event_list.is_empty());

    MWFWrk::close_worker(&worker_id, &()).await.unwrap();
    MWFWrk::wait_worker_close(&worker_id, Some(1000)).await.unwrap();

    MWF::close().unwrap();
}

// MWF uses a global runtime instance.
// Integration tests must run serially.
#[tokio::test(flavor = "multi_thread")]
#[serial]
async fn test_send_messages_cancellation_releases_reserved_capacity() {
    const CHANNEL_CAPACITY: usize = 2;

    let configuration = MWFConfiguration { worker_default_configuration: WorkerDefaultConfiguration { normal_channel_capacity: CHANNEL_CAPACITY, priority_channel_capacity: CHANNEL_CAPACITY, ..Default::default() }, log_file_path: None, ..Default::default() };

    MWF::init_with_configuration(configuration).unwrap();
    MWF::register_worker_type::<MessageBatchTestWorker>().unwrap();

    let (result_sender, mut result_receiver) = mpsc::unbounded_channel();
    let (blocker_started_sender, mut blocker_started_receiver) = mpsc::unbounded_channel();

    let blocker_release = Arc::new(Semaphore::new(0));

    let configuration = MessageBatchTestWorkerConfig { result_sender, blocker_started_sender, blocker_release: blocker_release.clone(), shared_payload: Arc::new(Vec::new()) };

    let worker_id = MWFWrk::spawn_worker(&MessageBatchTestWorker::worker_type_id(), &EntityID::new_external("MAIN")).unwrap();

    MWFWrk::init_worker(&worker_id, &configuration).await.unwrap();
    MWFWrk::wait_worker_init(&worker_id, Some(1000)).await.unwrap();

    let sender_id = EntityID::new_external("MAIN");

    // Block the worker inside its message callback.
    MWFWrk::send_message(&sender_id, &worker_id, &"BLOCKER", &()).await.unwrap();

    tokio::time::timeout(Duration::from_secs(2), blocker_started_receiver.recv()).await.expect("Worker did not start the blocking callback").expect("Blocker notification channel closed unexpectedly");

    // ---------------------------------------------------------------------
    // Normal channel cancellation.
    // ---------------------------------------------------------------------

    // Occupy one slot in the normal channel.
    MWFWrk::send_message(&sender_id, &worker_id, &"QUEUED_NORMAL", &()).await.unwrap();

    assert_eq!(MWFWrk::get_worker_status(&worker_id).unwrap().normal_channel_size, 1);

    // Start a normal batch that requires two slots.
    let (normal_pending_sender, normal_pending_receiver) = oneshot::channel();

    let normal_sender_id = sender_id.clone();
    let normal_receiver_id = worker_id.clone();

    let normal_batch_task = tokio::spawn(async move {
        let message_ids = ["CANCELLED_NORMAL_1", "CANCELLED_NORMAL_2"];
        let message_data = [MessageData::new(&()), MessageData::new(&())];

        wait_for_pending_send(MWFWrk::send_messages(&normal_sender_id, &normal_receiver_id, &message_ids, &message_data), normal_pending_sender).await
    });

    tokio::time::timeout(Duration::from_secs(2), normal_pending_receiver).await.expect("Normal batch did not wait for channel capacity").expect("Normal batch task terminated before waiting");

    // One channel slot is reserved, but the batch has not been admitted.
    assert_eq!(MWFWrk::get_worker_status(&worker_id).unwrap().normal_channel_size, 2);
    assert!(!normal_batch_task.is_finished());

    // Cancel the pending normal batch.
    normal_batch_task.abort();

    let normal_batch_result = normal_batch_task.await;

    assert!(matches!(normal_batch_result, Err(error) if error.is_cancelled()));

    // The partially reserved channel capacity must be released.
    assert_eq!(MWFWrk::get_worker_status(&worker_id).unwrap().normal_channel_size, 1);

    // Verify that another normal message can use the released capacity.
    tokio::time::timeout(Duration::from_secs(2), MWFWrk::send_message(&sender_id, &worker_id, &"NORMAL_AFTER_CANCEL", &())).await.expect("Normal send did not complete after batch cancellation").unwrap();

    assert_eq!(MWFWrk::get_worker_status(&worker_id).unwrap().normal_channel_size, 2);

    // ---------------------------------------------------------------------
    // Priority channel cancellation.
    // ---------------------------------------------------------------------

    // Occupy one slot in the priority channel.
    MWFWrk::send_priority_message(&sender_id, &worker_id, &"QUEUED_PRIORITY", &()).await.unwrap();

    assert_eq!(MWFWrk::get_worker_status(&worker_id).unwrap().priority_channel_size, 1);

    // Start a priority batch that requires two slots.
    let (priority_pending_sender, priority_pending_receiver) = oneshot::channel();

    let priority_sender_id = sender_id.clone();
    let priority_receiver_id = worker_id.clone();

    let priority_batch_task = tokio::spawn(async move {
        let message_ids = ["CANCELLED_PRIORITY_1", "CANCELLED_PRIORITY_2"];
        let message_data = [MessageData::new(&()), MessageData::new(&())];

        wait_for_pending_send(MWFWrk::send_priority_messages(&priority_sender_id, &priority_receiver_id, &message_ids, &message_data), priority_pending_sender).await
    });

    tokio::time::timeout(Duration::from_secs(2), priority_pending_receiver).await.expect("Priority batch did not wait for channel capacity").expect("Priority batch task terminated before waiting");

    // One channel slot is reserved, but the batch has not been admitted.
    assert_eq!(MWFWrk::get_worker_status(&worker_id).unwrap().priority_channel_size, 2);
    assert!(!priority_batch_task.is_finished());

    // Cancel the pending priority batch.
    priority_batch_task.abort();

    let priority_batch_result = priority_batch_task.await;

    assert!(matches!(priority_batch_result, Err(error) if error.is_cancelled()));

    // The partially reserved channel capacity must be released.
    assert_eq!(MWFWrk::get_worker_status(&worker_id).unwrap().priority_channel_size, 1);

    // Verify that another priority message can use the released capacity.
    tokio::time::timeout(Duration::from_secs(2), MWFWrk::send_priority_message(&sender_id, &worker_id, &"PRIORITY_AFTER_CANCEL", &())).await.expect("Priority send did not complete after batch cancellation").unwrap();

    assert_eq!(MWFWrk::get_worker_status(&worker_id).unwrap().priority_channel_size, 2);

    // ---------------------------------------------------------------------
    // Verify that only the admitted individual messages are processed.
    // ---------------------------------------------------------------------

    // Release the worker.
    blocker_release.add_permits(1);

    let mut received_messages = Vec::new();

    for _ in 0..5 {
        let received_data = tokio::time::timeout(Duration::from_secs(2), result_receiver.recv()).await.expect("Timed out waiting for a worker message").expect("Worker result channel closed unexpectedly");

        received_messages.push(received_data);
    }

    // Priority messages follow LIFO, while normal messages follow FIFO.
    assert_eq!(received_messages, vec!["BLOCKER", "PRIORITY_AFTER_CANCEL", "QUEUED_PRIORITY", "QUEUED_NORMAL", "NORMAL_AFTER_CANCEL",]);

    MWFWrk::close_worker(&worker_id, &()).await.unwrap();
    MWFWrk::wait_worker_close(&worker_id, Some(1000)).await.unwrap();

    // No message from either cancelled batch must have been processed.
    assert!(matches!(result_receiver.try_recv(), Err(mpsc::error::TryRecvError::Empty)), "A message from a cancelled batch was unexpectedly processed");

    MWF::close().unwrap();
}
