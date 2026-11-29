//! Tests for worker configuration.
//!
//! These tests verify that:
//! - Workers spawned with `spawn_worker()` use the framework default configuration.
//! - Workers spawned with `spawn_worker_with_config()` use the provided configuration.
//! - `get_worker_config()` returns the configuration associated with a worker.
//! - `get_worker_status()` reports the worker's actual channel capacities and reservation timeout.
//! - Invalid worker configurations are rejected.

use dev_support::simulation_worker::{SimulationBehavior, SimulationWorker, SimulationWorkerConfig};
use mwf::*;
use serial_test::serial;

// MWF uses a global runtime instance.
// Integration tests must run serially.
#[tokio::test(flavor = "multi_thread")]
#[serial]
async fn test_worker_configuration() {
    MWF::init().unwrap();

    MWF::register_worker_type::<SimulationWorker>().unwrap();

    let parent_id = EntityID::new_external("MAIN");

    // Retrieve the framework default configuration.
    let default_configuration = MWF::get_config().unwrap().worker_default_config;

    // Spawn a worker using the framework default configuration.
    let default_worker_id = MWFWrk::spawn_worker(&SimulationWorker::worker_type_id(), &parent_id).unwrap();

    let default_worker_config = MWFWrk::get_worker_config(&default_worker_id).unwrap();

    assert_eq!(default_worker_config.normal_channel_capacity, default_configuration.normal_channel_capacity);
    assert_eq!(default_worker_config.priority_channel_capacity, default_configuration.priority_channel_capacity);
    assert_eq!(default_worker_config.channel_reservation_timeout_ms, default_configuration.channel_reservation_timeout_ms);

    // Spawn a worker using a custom configuration.
    let custom_configuration = WorkerConfig { normal_channel_capacity: 3, priority_channel_capacity: 2, channel_reservation_timeout_ms: 321 };

    let custom_worker_id = MWFWrk::spawn_worker_with_config(&SimulationWorker::worker_type_id(), &parent_id, &custom_configuration).unwrap();

    // Verify the configuration stored for the worker.
    let actual_configuration = MWFWrk::get_worker_config(&custom_worker_id).unwrap();

    assert_eq!(actual_configuration.normal_channel_capacity, 3);
    assert_eq!(actual_configuration.priority_channel_capacity, 2);
    assert_eq!(actual_configuration.channel_reservation_timeout_ms, 321);

    // Verify that the worker status exposes its actual configuration.
    let worker_status = MWFWrk::get_worker_status(&custom_worker_id).unwrap();

    assert_eq!(worker_status.normal_channel_capacity, 3);
    assert_eq!(worker_status.priority_channel_capacity, 2);
    assert_eq!(worker_status.channel_reservation_timeout_ms, 321);

    // Close the workers.
    for worker_id in [&default_worker_id, &custom_worker_id] {
        MWFWrk::init_worker(worker_id, &SimulationWorkerConfig { init_delay_ms: 0, close_delay_ms: 0, simulation_behavior: SimulationBehavior::DoNothing, wait_children_close: false, wait_children_close_timeout_ms: None }).await.unwrap();
    }

    let worker_ids = vec![default_worker_id, custom_worker_id];

    MWFWrk::wait_worker_list_init(&worker_ids, Some(1000)).await.unwrap();

    MWFWrk::close_worker_list(&worker_ids, &[MessageData::new(&()), MessageData::new(&())]).await.unwrap();

    MWFWrk::wait_worker_list_close(&worker_ids, Some(1000)).await.unwrap();

    MWF::close().unwrap();
}

#[tokio::test(flavor = "multi_thread")]
#[serial]
async fn test_worker_invalid_configuration() {
    MWF::init().unwrap();

    MWF::register_worker_type::<SimulationWorker>().unwrap();

    let parent_id = EntityID::new_external("MAIN");

    let invalid_configurations = [WorkerConfig { normal_channel_capacity: 0, ..Default::default() }, WorkerConfig { priority_channel_capacity: 0, ..Default::default() }, WorkerConfig { channel_reservation_timeout_ms: 0, ..Default::default() }];

    for configuration in invalid_configurations {
        let result = MWFWrk::spawn_worker_with_config(&SimulationWorker::worker_type_id(), &parent_id, &configuration);

        assert!(matches!(result, Err(MWFError::Worker_InvalidConfiguration)));
    }

    MWF::close().unwrap();
}

#[tokio::test(flavor = "multi_thread")]
#[serial]
async fn test_worker_configuration_with_one_millisecond_timeout() {
    MWF::init().unwrap();

    MWF::register_worker_type::<SimulationWorker>().unwrap();

    let parent_id = EntityID::new_external("MAIN");

    // Configure the worker with the minimum valid reservation timeout.
    let worker_configuration = WorkerConfig { channel_reservation_timeout_ms: 1, ..Default::default() };

    let worker_id = MWFWrk::spawn_worker_with_config(&SimulationWorker::worker_type_id(), &parent_id, &worker_configuration).unwrap();

    let init_data = SimulationWorkerConfig { init_delay_ms: 0, close_delay_ms: 0, simulation_behavior: SimulationBehavior::DoNothing, wait_children_close: false, wait_children_close_timeout_ms: None };

    // Initialize the worker.
    MWFWrk::init_worker(&worker_id, &init_data).await.unwrap();
    MWFWrk::wait_worker_init(&worker_id, Some(1000)).await.unwrap();

    // Verify that the message can be admitted and processed with a 1 ms reservation timeout.
    // No operation-level timeout is applied.
    MWFWrk::send_message_and_wait(&parent_id, &worker_id, &"MESSAGE_WITH_1MS_TIMEOUT", MessageWaitMode::WaitThisMessage, &(), None).await.unwrap();

    // Abort the worker to keep this test focused on message admission.
    MWFWrk::abort_worker(&worker_id).unwrap();

    MWF::close().unwrap();
}
