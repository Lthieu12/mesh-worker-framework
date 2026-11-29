use super::super::MWFWrk;
use crate::mwf::MWFError;
use crate::mwf_wrk::types::EntityID;

impl MWFWrk {
    /// Requests closure of the direct child workers of an entity.
    ///
    /// The child list is obtained when this function starts; children created afterwards are not
    /// included. A Close command is queued for each child sequentially, with the corresponding
    /// closing data. Each worker enters `Closing` before MWF waits for channel capacity. The
    /// worker's configured channel reservation timeout applies to each request.
    ///
    /// This function only queues the Close commands; it does not wait for `on_close()` to finish.
    /// If a request fails, processing stops. Previously queued Close commands remain in effect,
    /// and children not yet processed are left unchanged. If a Close command cannot be queued,
    /// that worker's state is restored to `Initialized`.
    ///
    /// # Arguments
    ///
    /// * `entity_id` - Entity whose direct child workers are requested to close.
    /// * `close_data` - Closing data for each child, in the same order as the child IDs.
    ///
    /// # Returns
    ///
    /// `Ok(())` if all child Close commands are queued, or an `MWFError` if the data count is
    /// incorrect or a child cannot be closed. Processing stops at the first error.
    pub async fn close_children<TCloseData>(entity_id: &EntityID, close_data: &[TCloseData]) -> Result<(), MWFError>
    where
        TCloseData: Clone + Send + Sync + 'static,
    {
        let worker_ids = MWFWrk::get_children_ids(entity_id)?;
        if worker_ids.len() != close_data.len() {
            return Err(MWFError::Worker_DataCountMismatch);
        }
        for (worker_id, worker_close_data) in worker_ids.iter().zip(close_data.iter()) {
            MWFWrk::close_worker(worker_id, worker_close_data).await?;
        }

        Ok(())
    }
}
