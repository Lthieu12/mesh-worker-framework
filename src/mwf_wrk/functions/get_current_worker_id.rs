use super::super::MWFWrk;
use crate::mwf::MWF;
use crate::mwf::MWFError;
use crate::mwf_wrk::types::WorkerID;
use crate::worker_task::current_worker_id;

impl MWFWrk {
    /// Returns the ID of the worker executing the current MWF task.
    ///
    /// This function can only be called from an MWF worker task.
    ///
    /// # Arguments
    ///
    /// None.
    ///
    /// # Returns
    ///
    /// The current worker ID, or `MWFError::Worker_CurrentContextUnavailable` when called outside an MWF worker task.
    pub fn get_current_worker_id() -> Result<WorkerID, MWFError> {
        // Ensure MWF is initialized and the current worker is still registered, when called from a worker context.
        drop(MWF::validate_api_context()?);

        match current_worker_id() {
            Some(worker_id) => Ok(worker_id),
            None => Err(MWFError::Worker_CurrentContextUnavailable),
        }
    }
}
