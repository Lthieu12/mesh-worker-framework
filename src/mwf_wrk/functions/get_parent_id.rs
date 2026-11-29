use super::super::MWFWrk;
use crate::mwf::MWF;
use crate::mwf::MWFError;
use crate::mwf_wrk::types::EntityID;
use crate::mwf_wrk::types::WorkerID;

impl MWFWrk {
    /// Returns the parent entity ID of the specified worker.
    ///
    /// # Arguments
    ///
    /// * `worker_id` - Identifier of the worker whose parent entity ID is requested.
    ///
    /// # Returns
    ///
    /// The parent entity ID, or an `MWFError` if the worker is not known to MWF.
    pub fn get_parent_id(worker_id: &WorkerID) -> Result<EntityID, MWFError> {
        // Ensure MWF is initialized and the current worker is still registered, when called from a worker context.
        let mwf_wrk_data_guard = MWF::validate_api_context()?;

        let mwf_data = mwf_wrk_data_guard.as_ref().ok_or(MWFError::Framework_NotInitialized)?;
        let parent_id = mwf_data.worker_registry.get_parent_id(worker_id)?;

        Ok(parent_id)
    }
}
