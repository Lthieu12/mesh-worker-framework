//! Integration tests for worker MessageFlow lifecycle and propagation.
//! 
//!  - `test_worker_abort_cleans_up_active_message_flow`:
//!   - Start a message flow and wait for the receiver to begin processing the message.
//!   - Abort the receiver while its message callback is still running.
//!   - Verify that the waiting caller receives `MessageFlow_WorkerTaskTerminated` directly.
//!   - Close MWF.
//!
//! - `test_message_flow_completes_with_message_flow_end`:
//!   - Execute a message flow that propagates across three successive messages handled by the same worker.
//!   - Complete the message flow through `message_flow_end()` on the third message.
//!   - Verify that the waiting caller receives `Ok(())`.
//!
//! - `test_message_flow_returns_business_error`:
//!   - Execute a message flow that fails through `message_flow_end()`.
//!   - Verify that the waiting caller receives `Worker_MessageError` containing the original business error.
//!   - Close the worker and MWF.
//!
//! - `test_message_flow_end_without_active_message_flow`:
//!   - Execute a message that calls `message_flow_end()` without an active message flow.
//!   - Verify that the worker returns `MessageFlow_NotActive` wrapped in `Worker_MessageError`.
//!   - Close the worker and MWF.
//!
//! - `test_message_flow_completes_after_waiter_timeout`:
//!   - Start a message flow with a short waiter timeout.
//!   - Verify that the caller receives `Operation_Timeout` before the worker completes the message.
//!   - Verify that the worker subsequently completes the message flow through `message_flow_end()`.
//!   - Verify that the worker remains operational after the late completion.
//! 
//! - `test_queued_message_cannot_end_completed_message_flow`:
//!   - Start a MessageFlow on a worker.
//!   - Queue a child message while the MessageFlow is active.
//!   - Complete the MessageFlow before the child message is processed.
//!   - Verify that the child message cannot complete the already completed MessageFlow.

use serial_test::serial;

use dev_support::dev_helper::*;
use dev_support::simulation_worker::{SimulationBehavior, SimulationWorker, SimulationWorkerConfig};
use mwf::*;

use async_trait::async_trait;
use tokio::sync::mpsc;

/// Worker used to test messages queued before MessageFlow completion.
struct CompletedMessageFlowTestWorker {
    result_sender: Option<mpsc::UnboundedSender<bool>>,
}

#[async_trait]
impl Worker for CompletedMessageFlowTestWorker {
    fn worker_type_id() -> WorkerTypeID {
        WorkerTypeID::new("CompletedMessageFlowTestWorker")
    }

    fn new() -> Self {
        Self { result_sender: None }
    }

    async fn on_init(&mut self, init_data: MessageData) -> Result<(), WorkerError> {
        self.result_sender = Some(init_data.into::<mpsc::UnboundedSender<bool>>()?);
        Ok(())
    }

    async fn on_message(&mut self, message: WorkerMessage) -> Result<(), WorkerError> {
        match message.message_id.as_str() {
            "ROOT" => {
                let worker_id = MWFWrk::get_current_worker_id()?;

                // Queue a child message while the current MessageFlow is still active.
                MWFWrk::send_message(
                    &EntityID::new_worker(worker_id.clone()),
                    &worker_id,
                    &MessageID::new("CHILD"),
                    &(),
                )
                .await?;

                // Complete the MessageFlow before the child message is processed.
                MWFWrk::message_flow_end(Ok(()))?;
            }

            "CHILD" => {
                // A completed MessageFlow must not be completed a second time.
                let is_not_active = matches!(
                    MWFWrk::message_flow_end(Ok(())),
                    Err(MWFError::MessageFlow_NotActive)
                );

                self.result_sender
                    .as_ref()
                    .ok_or_else(|| anyhow::anyhow!("Result sender is unavailable"))?
                    .send(is_not_active)
                    .map_err(|error| anyhow::anyhow!("Failed to report MessageFlow result: {error}"))?;
            }

            _ => {
                return Err(anyhow::anyhow!("Unexpected message ID"));
            }
        }

        Ok(())
    }

    async fn on_close(&mut self, _close_data: MessageData) -> Result<(), WorkerError> {
        Ok(())
    }
}

/// Verify that aborting a worker completes its active message flows with a termination error.
#[tokio::test(flavor = "multi_thread")]
#[serial]
async fn test_worker_abort_cleans_up_active_message_flow() {
    MWF::init().unwrap();
    MWFLog::set_log_mode(LogMode::LogAll, None).unwrap();
    MWF::register_worker_type::<SimulationWorker>().unwrap();

    let parent_id = EntityID::new_external("MAIN");
    let worker_id = MWFWrk::spawn_worker(&SimulationWorker::worker_type_id(), &parent_id).unwrap();

    let configuration = SimulationWorkerConfig { init_delay_ms: 0, close_delay_ms: 0, simulation_behavior: SimulationBehavior::Message_Wait { message_delay_ms: 2_000 }, wait_children_close: false, wait_children_close_timeout_ms: None };

    MWFWrk::init_worker(&worker_id, &configuration).await.unwrap();
    MWFWrk::wait_worker_list_init(&vec![worker_id.clone()], Some(1_000)).await.unwrap();

    // Capture the latest log ID so the test can wait for this specific callback to start.
    let initial_log_list = MWFLog::wait_log(None).await.unwrap().expect("Expected log events");
    let mut last_log_instance_id = initial_log_list.last_log_instance_id;

    // WaitMessageFlow is owned by the receiver, so aborting this worker must
    // notify the caller even though its message callback has not completed.
    let sender_id = EntityID::new_external("TEST");
    let message_id = MessageID::new("ACTIVE_FLOW");
    let worker_id_for_wait = worker_id.clone();
    let message_id_for_wait = message_id.clone();
    let wait_handle = tokio::spawn(async move { MWFWrk::send_message_and_wait(&sender_id, &worker_id_for_wait, &message_id_for_wait, MessageWaitMode::WaitThisMessageFlow, &(), Some(3_000)).await });

    // Wait for the receiver's START log instead of relying on a scheduling delay.
    tokio::time::timeout(std::time::Duration::from_secs(2), async {
        loop {
            let log_list = MWFLog::wait_log(last_log_instance_id).await.unwrap().expect("Expected log events");
            last_log_instance_id = log_list.last_log_instance_id;

            let callback_started = log_list.log_event_list.iter().any(|log_event| {
                log_event.worker_id == worker_id
                    && log_event.log_status == LogStatus::Start
                    && matches!(
                        &log_event.log_action,
                        LogAction::WorkerMessage { message_id: logged_message_id, .. }
                            if logged_message_id == &message_id
                    )
            });

            if callback_started {
                break;
            }
        }
    })
    .await
    .expect("SimulationWorker did not start processing the message");

    MWFWrk::abort_worker_list(&[worker_id.clone(), worker_id.clone()]).unwrap();

    let result = tokio::time::timeout(std::time::Duration::from_secs(2), wait_handle).await.expect("Message flow waiter did not complete after worker abort").expect("Message flow waiter task panicked");

    MWF::close().unwrap();

    match result {
        Err(MWFError::MessageFlow_WorkerTaskTerminated { worker_id: terminated_worker_id }) => {
            assert_eq!(terminated_worker_id, worker_id);
        }
        other => panic!("Expected MessageFlow_WorkerTaskTerminated, got: {other:?}"),
    }
}

/// Verify that message_flow_end() completes an active message flow successfully.
#[tokio::test(flavor = "multi_thread")]
#[serial]
async fn test_message_flow_completes_with_message_flow_end() {
    MWF::init().unwrap();
    MWFLog::set_log_mode(LogMode::LogAll, None).unwrap();
    MWF::register_worker_type::<SimulationWorker>().unwrap();

    let parent_id = EntityID::new_external("MAIN");
    let worker_id = MWFWrk::spawn_worker(&SimulationWorker::worker_type_id(), &parent_id).unwrap();

    let configuration = SimulationWorkerConfig { init_delay_ms: 0, close_delay_ms: 0, simulation_behavior: SimulationBehavior::MessageFlow_EndChained { message_delay_ms: 100 }, wait_children_close: false, wait_children_close_timeout_ms: None };

    MWFWrk::init_worker(&worker_id, &configuration).await.unwrap();
    MWFWrk::wait_worker_list_init(&vec![worker_id.clone()], Some(1_000)).await.unwrap();

    let sender_id = EntityID::new_external("TEST");
    let message_id = MessageID::new("MESSAGE_FLOW_END_CHAINED");

    let result = MWFWrk::send_message_and_wait(&sender_id, &worker_id, &message_id, MessageWaitMode::WaitThisMessageFlow, &(), Some(2_000)).await;

    let _log_list = MWFLog::wait_log(None).await.unwrap();

    print_log_list().await;

    MWFWrk::close_worker(&worker_id, &()).await.unwrap();
    MWFWrk::wait_worker_list_close(&vec![worker_id], Some(1_000)).await.unwrap();
    MWF::close().unwrap();

    assert!(result.is_ok(), "Expected message_flow_end() to complete the message flow successfully, got: {result:?}");
}

/// Verify that message_flow_end() returns a business error through the message flow.
#[tokio::test(flavor = "multi_thread")]
#[serial]
async fn test_message_flow_returns_business_error() {
    MWF::init().unwrap();
    MWF::register_worker_type::<SimulationWorker>().unwrap();

    let parent_id = EntityID::new_external("MAIN");
    let worker_id = MWFWrk::spawn_worker(&SimulationWorker::worker_type_id(), &parent_id).unwrap();

    let configuration = SimulationWorkerConfig { init_delay_ms: 0, close_delay_ms: 0, simulation_behavior: SimulationBehavior::MessageFlow_EndFail { message_delay_ms: 100 }, wait_children_close: false, wait_children_close_timeout_ms: None };

    MWFWrk::init_worker(&worker_id, &configuration).await.unwrap();
    MWFWrk::wait_worker_list_init(&vec![worker_id.clone()], Some(1_000)).await.unwrap();

    let sender_id = EntityID::new_external("TEST");
    let message_id = MessageID::new("MESSAGE_FLOW_END_FAIL");

    let result = MWFWrk::send_message_and_wait(&sender_id, &worker_id, &message_id, MessageWaitMode::WaitThisMessageFlow, &(), Some(2_000)).await;

    MWFWrk::close_worker(&worker_id, &()).await.unwrap();
    MWFWrk::wait_worker_list_close(&vec![worker_id], Some(1_000)).await.unwrap();
    MWF::close().unwrap();

    match result {
        Err(MWFError::Worker_MessageError(error)) => {
            assert!(error.to_string().contains("Simulation message failure"), "Expected the original message flow error message, got: {error}");
        }
        other => panic!("Expected Worker_MessageError, got: {other:?}"),
    }
}

/// Verify that message_flow_end() fails when no message flow is active.
#[tokio::test(flavor = "multi_thread")]
#[serial]
async fn test_message_flow_end_without_active_message_flow() {
    MWF::init().unwrap();
    MWF::register_worker_type::<SimulationWorker>().unwrap();

    let parent_id = EntityID::new_external("MAIN");
    let worker_id = MWFWrk::spawn_worker(&SimulationWorker::worker_type_id(), &parent_id).unwrap();

    let configuration = SimulationWorkerConfig { init_delay_ms: 0, close_delay_ms: 0, simulation_behavior: SimulationBehavior::MessageFlow_End { message_delay_ms: 0 }, wait_children_close: false, wait_children_close_timeout_ms: None };

    MWFWrk::init_worker(&worker_id, &configuration).await.unwrap();
    MWFWrk::wait_worker_list_init(&vec![worker_id.clone()], Some(1_000)).await.unwrap();

    let sender_id = EntityID::new_external("TEST");
    let message_id = MessageID::new("MESSAGE_FLOW_END_WITHOUT_FLOW");

    let result = MWFWrk::send_message_and_wait(&sender_id, &worker_id, &message_id, MessageWaitMode::WaitThisMessage, &(), Some(2_000)).await;

    MWFWrk::close_worker(&worker_id, &()).await.unwrap();
    MWFWrk::wait_worker_list_close(&vec![worker_id], Some(1_000)).await.unwrap();
    MWF::close().unwrap();

    assert!(
        matches!(result, Err(MWFError::Worker_MessageError(ref error))
            if error.downcast_ref::<MWFError>().is_some_and(|error| matches!(error, MWFError::MessageFlow_NotActive))),
        "Expected MessageFlow_NotActive wrapped in Worker_MessageError, got: {result:?}"
    );
}

/// Verify that message_flow_end() completes a message flow even after its waiter timed out.
#[tokio::test(flavor = "multi_thread")]
#[serial]
async fn test_message_flow_completes_after_waiter_timeout() {
    MWF::init().unwrap();
    MWFLog::set_log_mode(LogMode::LogAll, None).unwrap();
    MWF::register_worker_type::<SimulationWorker>().unwrap();

    let parent_id = EntityID::new_external("MAIN");
    let worker_id = MWFWrk::spawn_worker(&SimulationWorker::worker_type_id(), &parent_id).unwrap();

    // The worker must finish processing after the caller's timeout.
    let configuration = SimulationWorkerConfig { init_delay_ms: 0, close_delay_ms: 0, simulation_behavior: SimulationBehavior::MessageFlow_End { message_delay_ms: 300 }, wait_children_close: false, wait_children_close_timeout_ms: None };

    MWFWrk::init_worker(&worker_id, &configuration).await.unwrap();
    MWFWrk::wait_worker_list_init(&vec![worker_id.clone()], Some(1_000)).await.unwrap();

    let initial_log_list = MWFLog::wait_log(None).await.unwrap().expect("Expected log events");
    let mut last_log_instance_id = initial_log_list.last_log_instance_id;

    let sender_id = EntityID::new_external("TEST");
    let message_id = MessageID::new("MESSAGE_FLOW_END_TIMEOUT");

    // The waiter must time out before the worker calls message_flow_end().
    let result = MWFWrk::send_message_and_wait(&sender_id, &worker_id, &message_id, MessageWaitMode::WaitThisMessageFlow, &(), Some(50)).await;

    assert!(matches!(result, Err(MWFError::Operation_Timeout)), "Expected Operation_Timeout, got: {result:?}");

    // Wait until the worker has completed its callback through message_flow_end().
    tokio::time::timeout(std::time::Duration::from_secs(2), async {
        loop {
            let log_list = MWFLog::wait_log(last_log_instance_id).await.unwrap().expect("Expected log events");
            last_log_instance_id = log_list.last_log_instance_id;

            let callback_completed = log_list.log_event_list.iter().any(|log_event| {
                log_event.worker_id == worker_id
                    && log_event.log_status == LogStatus::Ok
                    && matches!(
                        &log_event.log_action,
                        LogAction::WorkerMessage { message_id: logged_message_id, .. }
                            if logged_message_id == &message_id
                    )
            });

            if callback_completed {
                break;
            }
        }
    })
    .await
    .expect("SimulationWorker did not complete the message callback after the waiter timed out");

    // The worker must remain operational after completing the timed-out flow.
    MWFWrk::close_worker(&worker_id, &()).await.unwrap();
    MWFWrk::wait_worker_list_close(&vec![worker_id], Some(1_000)).await.unwrap();

    MWF::close().unwrap();
}

/// Verify that a queued message cannot end a MessageFlow that has already completed.
#[tokio::test(flavor = "multi_thread")]
#[serial]
async fn test_queued_message_cannot_end_completed_message_flow() {
    MWF::init().unwrap();
    MWF::register_worker_type::<CompletedMessageFlowTestWorker>().unwrap();

    let (result_sender, mut result_receiver) = mpsc::unbounded_channel::<bool>();

    let parent_id = EntityID::new_external("MAIN");
    let worker_id = MWFWrk::spawn_worker(&CompletedMessageFlowTestWorker::worker_type_id(), &parent_id).unwrap();

    MWFWrk::init_worker(&worker_id, &result_sender).await.unwrap();
    MWFWrk::wait_worker_list_init(&vec![worker_id.clone()], Some(1_000)).await.unwrap();

    let sender_id = EntityID::new_external("TEST");
    let message_id = MessageID::new("ROOT");

    // Wait for the root MessageFlow to complete.
    let flow_result = MWFWrk::send_message_and_wait(
        &sender_id,
        &worker_id,
        &message_id,
        MessageWaitMode::WaitThisMessageFlow,
        &(),
        Some(2_000),
    )
    .await;

    // Wait for the queued child message to report its result.
    let child_result = tokio::time::timeout(std::time::Duration::from_secs(2), result_receiver.recv())
        .await
        .expect("Timed out waiting for the child message")
        .expect("Child message result channel was closed");

    MWFWrk::close_worker(&worker_id, &()).await.unwrap();
    MWFWrk::wait_worker_list_close(&vec![worker_id], Some(1_000)).await.unwrap();

    MWF::close().unwrap();

    assert!(flow_result.is_ok(), "Expected the root MessageFlow to complete successfully: {flow_result:?}");

    assert!(child_result, "Child message unexpectedly completed an already completed MessageFlow");
}