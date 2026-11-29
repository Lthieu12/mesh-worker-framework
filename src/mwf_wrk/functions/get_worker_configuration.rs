use super::super::MWFWrk;
use crate::mwf::MWF;
use crate::mwf::MWF_WRK_DATA;
use crate::mwf::MWFError;
use crate::mwf::MWFPanic;
use crate::mwf_wrk::types::{WorkerConfiguration, WorkerID};

impl MWFWrk {
    /// Retrieves the configuration associated with a worker.
    ///
    /// # Arguments
    ///
    /// * `worker_id` - Identifier of the worker.
    ///
    /// # Returns
    ///
    /// The worker configuration, or an error if the worker is not registered.
    pub fn get_worker_configuration(worker_id: &WorkerID) -> Result<WorkerConfiguration, MWFError> {
        // Ensure MWF is initialized and the current worker is still registered, when called from a worker context.
        drop(MWF::validate_api_context()?);

        let mwf_wrk_data_guard = MWF_WRK_DATA.read().expect(MWFPanic::MWFWrkData_ReadLockPoisoned.message());

        let mwf_wrk_data = mwf_wrk_data_guard.as_ref().ok_or(MWFError::Framework_NotInitialized)?;

        mwf_wrk_data.worker_registry.get_worker_configuration(worker_id)
    }
}
