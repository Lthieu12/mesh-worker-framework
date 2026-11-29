use super::super::MWFWrk;
use crate::mwf::MWFError;
use crate::mwf_wrk::types::EntityID;

impl MWFWrk {
    /// Requests initialization of the direct child workers of an entity.
    ///
    /// The child list is obtained when this function starts; children created afterwards are not
    /// included. Init commands are queued sequentially with the corresponding initialization
    /// data. Each worker enters `Initializing` when its Init command is admitted to its command
    /// channel.
    ///
    /// This function only queues the Init commands; it does not wait for `on_init()` to finish.
    /// If an error occurs, processing stops. Previously queued Init commands remain in effect,
    /// and children not yet processed are left unchanged.
    ///
    /// # Arguments
    ///
    /// * `entity_id` - Entity whose direct child workers are requested to initialize.
    /// * `init_data` - Initialization data for each child, in the same order as the child IDs.
    ///
    /// # Returns
    ///
    /// `Ok(())` if all child Init commands are queued, or an `MWFError` if the data count is
    /// incorrect or a child cannot be initialized. Processing stops at the first error.
    pub async fn init_children<TInitData>(entity_id: &EntityID, init_data: &[TInitData]) -> Result<(), MWFError>
    where
        TInitData: Clone + Send + Sync + 'static,
    {
        let worker_ids = MWFWrk::get_children_ids(entity_id)?;
        if worker_ids.len() != init_data.len() {
            return Err(MWFError::Worker_DataCountMismatch);
        }
        for (worker_id, worker_init_data) in worker_ids.iter().zip(init_data.iter()) {
            MWFWrk::init_worker(worker_id, worker_init_data).await?;
        }

        Ok(())
    }
}
