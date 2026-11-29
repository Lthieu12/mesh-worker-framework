use super::super::MWFWrk;
use crate::mwf::MWF;
use crate::mwf::MWFError;
use crate::mwf_wrk::types::EntityID;
use crate::worker_task::current_parent_id;

impl MWFWrk {
    /// Returns the parent entity ID of the worker executing the current MWF task.
    ///
    /// This function can only be called from an MWF worker task.
    ///
    /// # Arguments
    ///
    /// None.
    ///
    /// # Returns
    ///
    /// The current worker's parent entity ID, or `MWFError::Worker_CurrentContextUnavailable`
    /// when called outside an MWF worker task.
    pub fn get_current_parent_id() -> Result<EntityID, MWFError> {
        // Ensure MWF is initialized and the current worker is still registered, when called from a worker context.
        drop(MWF::validate_api_context()?);

        match current_parent_id() {
            Some(parent_id) => Ok(parent_id),
            None => Err(MWFError::Worker_CurrentContextUnavailable),
        }
    }
}
