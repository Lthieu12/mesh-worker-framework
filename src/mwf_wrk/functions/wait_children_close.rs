use super::super::MWFWrk;
use crate::mwf::MWFError;
use crate::mwf_wrk::types::EntityID;

impl MWFWrk {
    /// Waits until all direct child workers of an entity are no longer registered with MWF.
    ///
    /// The child IDs are obtained when this function is called. Children created afterwards are
    /// not included in the wait.
    ///
    /// # Arguments
    ///
    /// * `entity_id` - Entity whose direct child workers are being waited on for closure.
    /// * `timeout_ms` - Optional timeout in milliseconds. `None` waits without an operation-level timeout.
    ///
    /// # Returns
    ///
    /// `Ok(())` when all selected children are no longer registered, or an `MWFError` if closure
    /// fails or the optional timeout expires.
    pub async fn wait_children_close(entity_id: &EntityID, timeout_ms: Option<u64>) -> Result<(), MWFError> {
        // Resolve the current child list and delegate the wait
        // operation to wait_worker_list_close().
        MWFWrk::wait_worker_list_close(&MWFWrk::get_children_ids(entity_id)?, timeout_ms).await
    }
}
