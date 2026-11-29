use super::super::MWFWrk;
use crate::mwf::MWF;
use crate::mwf::MWF_WRK_DATA;
use crate::mwf::MWFError;
use crate::mwf::MWFPanic;
use crate::mwf_wrk::types::{WorkerConfig, WorkerID};

impl MWFWrk {
    /// Returns a copy of the configuration associated with a worker.
    ///
    /// The returned [`WorkerConfig`] contains the channel capacities and channel reservation
    /// timeout used by that worker.
    ///
    /// # Arguments
    ///
    /// * `worker_id` - Identifier of the worker whose configuration is requested.
    ///
    /// # Returns
    ///
    /// A copy of the worker's [`WorkerConfig`], or an `MWFError` if MWF is not initialized or the
    /// worker is not known to MWF.
    pub fn get_worker_config(worker_id: &WorkerID) -> Result<WorkerConfig, MWFError> {
        // Ensure MWF is initialized and the current worker is still registered, when called from a worker context.
        drop(MWF::validate_api_context()?);

        let mwf_wrk_data_guard = MWF_WRK_DATA.read().expect(MWFPanic::MWFWrkData_ReadLockPoisoned.message());

        let mwf_wrk_data = mwf_wrk_data_guard.as_ref().ok_or(MWFError::Framework_NotInitialized)?;

        mwf_wrk_data.worker_registry.get_worker_config(worker_id)
    }
}
