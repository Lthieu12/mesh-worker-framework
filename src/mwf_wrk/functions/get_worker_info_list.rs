use super::super::MWFWrk;
use crate::mwf::MWF;
use crate::mwf::MWFError;
use crate::mwf_wrk::types::WorkerList;

impl MWFWrk {
    /// Returns a snapshot of the information for all workers currently known to MWF.
    ///
    /// This information is intended for runtime inspection, monitoring, and user interfaces.
    ///
    /// # Arguments
    ///
    /// None.
    ///
    /// # Returns
    ///
    /// A [`WorkerList`] snapshot, or an `MWFError` if MWF is not initialized.
    pub fn get_worker_info_list() -> Result<WorkerList, MWFError> {
        // Ensure MWF is initialized and the current worker is still registered, when called from a worker context.
        let mwf_wrk_data_guard = MWF::validate_api_context()?;

        let mwf_data = mwf_wrk_data_guard.as_ref().ok_or(MWFError::Framework_NotInitialized)?;

        Ok(WorkerList { worker_info_list: mwf_data.worker_registry.get_worker_info_list() })
    }
}
