use super::super::MWFWrk;
use crate::mwf::MWF;
use crate::mwf::MWF_DATA;
use crate::mwf::MWFError;
use crate::mwf::MWFPanic;
use crate::mwf_wrk::types::{EntityID, WorkerConfig, WorkerID, WorkerTypeID};

impl MWFWrk {
    /// Spawns a worker using the supplied [`WorkerConfig`].
    ///
    /// The worker uses the channel capacities and channel reservation timeout specified in the
    /// provided configuration, independently of the framework defaults.
    ///
    /// # Arguments
    ///
    /// * `worker_type_id` - Identifier of the registered worker type to spawn.
    /// * `parent_id` - Entity that will be the parent of the new worker.
    /// * `worker_config` - Configuration to apply to the new worker.
    ///
    /// # Returns
    ///
    /// The ID of the newly spawned worker, or an `MWFError` if the type, parent, configuration,
    /// or framework state is invalid.
    pub fn spawn_worker_with_config<TWorkerTypeID>(worker_type_id: &TWorkerTypeID, parent_id: &EntityID, worker_config: &WorkerConfig) -> Result<WorkerID, MWFError>
    where
        TWorkerTypeID: Into<WorkerTypeID> + Clone,
    {
        // Ensure MWF is initialized and the current worker is still registered, when called from a worker context.
        drop(MWF::validate_api_context()?);

        let worker_type_id = worker_type_id.clone().into();

        // Ensure the worker type and parent entity identifiers are valid.
        if !worker_type_id.is_valid() {
            return Err(MWFError::WorkerType_Invalid { worker_type_id });
        }
        if !parent_id.is_valid() {
            return Err(MWFError::Entity_Invalid { entity_id: parent_id.clone() });
        }

        // Validate the worker configuration.
        if worker_config.normal_channel_capacity == 0 || worker_config.priority_channel_capacity == 0 || worker_config.channel_reservation_timeout_ms == 0 {
            return Err(MWFError::Worker_InvalidConfiguration);
        }

        // Ensure the framework has been initialized.
        let mwf_data_guard = MWF_DATA.read().expect(MWFPanic::MWFData_ReadLockPoisoned.message());
        let mwf_data = mwf_data_guard.as_ref().ok_or(MWFError::Framework_NotInitialized)?;

        // Ensure the worker type has been registered.
        if !mwf_data.worker_type_registry.contains_worker_type(&worker_type_id) {
            return Err(MWFError::WorkerType_NotRegistered);
        }

        // Retrieve the constructor associated with the WorkerTypeID.
        let worker_constructor = mwf_data.worker_type_registry.get_worker_constructor(&worker_type_id)?;

        // Create a new worker instance.
        let worker = worker_constructor();

        // Register the worker before releasing the MWF data lock.
        // This prevents MWF::close() from passing its shutdown synchronization
        // while a worker is still being created.
        let result = MWFWrk::spawn_worker_instance(worker_type_id, worker, parent_id, Some(worker_config.clone()));

        drop(mwf_data_guard);

        result
    }
}
