use super::super::MWFWrk;
use crate::mwf::MWFError;
use crate::mwf_wrk::types::EntityID;

impl MWFWrk {
    /// Waits until all direct child workers of an entity have completed initialization.
    ///
    /// The child IDs are obtained when this function is called. Children created afterwards are
    /// not included in the wait.
    ///
    /// # Arguments
    ///
    /// * `entity_id` - Entity whose direct child workers are being waited on for initialization.
    /// * `timeout_ms` - Optional timeout in milliseconds. `None` waits without an operation-level timeout.
    ///
    /// # Returns
    ///
    /// `Ok(())` when all selected children are initialized, or an `MWFError` if initialization
    /// fails or the optional timeout expires.
    pub async fn wait_children_init(entity_id: &EntityID, timeout_ms: Option<u64>) -> Result<(), MWFError> {
        // Resolve the current child list and delegate the wait
        // operation to wait_worker_list_init().
        MWFWrk::wait_worker_list_init(&MWFWrk::get_children_ids(entity_id)?, timeout_ms).await
    }
}
