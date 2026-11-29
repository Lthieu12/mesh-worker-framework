use super::super::MWFWrk;
use crate::mwf::MWFError;
use crate::mwf_wrk::types::WorkerID;

impl MWFWrk {
    /// Requests initialization of multiple workers in the order provided.
    ///
    /// Init commands are queued sequentially with the corresponding initialization data. Each
    /// worker enters `Initializing` when its Init command is admitted to its normal command channel.
    /// This function does not wait for `on_init()` to finish.
    ///
    /// If an error occurs, processing stops. Previously queued Init commands remain in effect,
    /// and workers not yet processed are left unchanged.
    ///
    /// Worker IDs are not deduplicated. If an ID occurs more than once, the first occurrence may
    /// queue the Init command; a later occurrence then fails because the worker is no longer in
    /// the `Created` state.
    ///
    /// # Arguments
    ///
    /// * `worker_ids` - Worker identifiers to initialize, in the supplied order.
    /// * `init_data` - Initialization data for each worker, in the same order as `worker_ids`.
    ///
    /// # Returns
    ///
    /// `Ok(())` if all Init commands are queued, or an `MWFError` when a worker cannot be
    /// initialized. Processing stops at the first error.
    pub async fn init_worker_list<TInitData>(worker_ids: &[WorkerID], init_data: &[TInitData]) -> Result<(), MWFError>
    where
        TInitData: Clone + Send + Sync + 'static,
    {
        if worker_ids.len() != init_data.len() {
            return Err(MWFError::Worker_DataCountMismatch);
        }
        for (worker_id, worker_init_data) in worker_ids.iter().zip(init_data.iter()) {
            MWFWrk::init_worker(worker_id, worker_init_data).await?;
        }

        Ok(())
    }
}
