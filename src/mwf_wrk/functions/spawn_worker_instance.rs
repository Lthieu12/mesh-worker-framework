use super::super::MWFWrk;
use crate::MWFLog;
use crate::mwf::MWF_WRK_DATA;
use crate::mwf::MWFError;
use crate::mwf::MWFPanic;
use crate::mwf_log::LogAction;
use crate::mwf_log::LogStatus;
use crate::mwf_wrk::traits::Worker;
use crate::mwf_wrk::types::{EntityID, WorkerConfiguration, WorkerID, WorkerState, WorkerTypeID};
use crate::worker_registry::WorkerRegistrationData;
use crate::worker_task::spawn_worker_task;
use std::time::Instant;

impl MWFWrk {
    /// Creates and registers a worker instance using the provided configuration.
    ///
    /// The worker's communication channels are created with the capacities specified
    /// in `WorkerConfiguration`.
    ///
    /// # Arguments
    ///
    /// * `worker_type_id` - Identifier of the worker type.
    /// * `worker` - Worker instance to spawn.
    /// * `parent_id` - Identifier of the entity that spawns this worker.
    /// * `worker_config` - Configuration applied to this worker instance.
    ///
    /// # Returns
    ///
    /// The identifier of the newly spawned worker, or an error if the operation fails.
    pub(crate) fn spawn_worker_instance(worker_type_id: WorkerTypeID, worker: Box<dyn Worker + Send>, parent_id: &EntityID, worker_config_override: Option<WorkerConfiguration>) -> Result<WorkerID, MWFError> {
        let mut mwf_data_guard = MWF_WRK_DATA.write().expect(MWFPanic::MWFWrkData_WriteLockPoisoned.message());
        let mwf_data = mwf_data_guard.as_mut().ok_or(MWFError::Framework_NotInitialized)?;

        let worker_config = worker_config_override.unwrap_or_else(|| WorkerConfiguration::from(mwf_data.worker_default_configuration.clone()));

        // Child workers can only be attached to an
        // initialized parent worker.
        //
        // This prevents creating new hierarchy branches
        // while the parent is starting up or shutting down.
        match parent_id {
            EntityID::Worker(parent_id_ref) => {
                let worker_state = mwf_data.worker_registry.get_worker_state(parent_id_ref)?;

                if worker_state != WorkerState::Initialized {
                    return Err(MWFError::Worker_NotInitialized);
                }
            }

            EntityID::External(_) => {}
        }

        let worker_id = mwf_data.worker_registry.generate_worker_id(&worker_type_id);

        let action_start_timer = Instant::now();

        // Channel used to send worker commands (like Init and Close) and messages to the worker.
        let (normal_sender_channel, normal_receiver_channel) = tokio::sync::mpsc::channel(worker_config.normal_channel_capacity);
        // Channel used to send priority commands and messages to the worker.
        let (priority_sender_channel, priority_receiver_channel) = tokio::sync::mpsc::channel(worker_config.priority_channel_capacity);

        // Spawn the Tokio task that will own the worker instance.
        //
        // Once spawned, MWF no longer owns the worker.
        // MWF communicates with the worker through channels and
        // tracks its execution through the JoinHandle.
        let join_handle = spawn_worker_task(worker, normal_receiver_channel, priority_receiver_channel, worker_id.clone(), parent_id.clone());

        // Store the worker resources in the Registry.
        //
        // The Registry stores:
        // - worker hierarchy information.
        // - worker configuration.
        // - Communication channels.
        // - JoinHandle associated with the Tokio task.
        match mwf_data.worker_registry.add_worker(&worker_id, WorkerRegistrationData { worker_type_id, parent_id: parent_id.clone(), worker_config, normal_sender_channel, priority_sender_channel, join_handle }) {
            Ok(()) => {}

            Err((error, join_handle)) => {
                // Abort the spawned Tokio task to avoid leaving
                // an orphan worker running.
                join_handle.abort();

                MWFLog::log_worker_event(action_start_timer, &worker_id, LogAction::WorkerSpawn, LogStatus::Error);

                return Err(error);
            }
        }

        MWFLog::log_worker_event(action_start_timer, &worker_id, LogAction::WorkerSpawn, LogStatus::Ok);

        drop(mwf_data_guard);

        Ok(worker_id)
    }
}
