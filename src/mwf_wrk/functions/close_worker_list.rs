use super::super::MWFWrk;
use crate::mwf::MWFError;
use crate::mwf_wrk::types::WorkerID;

impl MWFWrk {
    /// Requests closure of multiple workers in the order provided.
    ///
    /// Each Close command is queued sequentially with its corresponding closing data. Each
    /// worker enters `Closing` before MWF waits for capacity in its normal command channel, and
    /// its own `channel_reservation_timeout_ms` applies to that request.
    ///
    /// This function only queues the Close commands; it does not wait for `on_close()` to finish.
    /// If an error occurs, processing stops. Previously queued Close commands remain in effect,
    /// and workers not yet processed are left unchanged. If a Close command cannot be queued,
    /// that worker's state is restored to `Initialized`.
    ///
    /// Worker IDs are not deduplicated. If an ID occurs more than once, the first occurrence may
    /// queue the Close command; a later occurrence then fails because the worker is no longer
    /// in the `Initialized` state.
    ///
    /// # Arguments
    ///
    /// * `worker_ids` - Worker identifiers to close, in the supplied order.
    /// * `close_data` - Closing data for each worker, in the same order as `worker_ids`.
    ///
    /// # Returns
    ///
    /// `Ok(())` if all Close commands are queued, or an `MWFError` when a worker cannot be closed.
    /// Processing stops at the first error.
    pub async fn close_worker_list<TCloseData>(worker_ids: &[WorkerID], close_data: &[TCloseData]) -> Result<(), MWFError>
    where
        TCloseData: Clone + Send + Sync + 'static,
    {
        if worker_ids.len() != close_data.len() {
            return Err(MWFError::Worker_DataCountMismatch);
        }
        for (worker_id, worker_close_data) in worker_ids.iter().zip(close_data.iter()) {
            MWFWrk::close_worker(worker_id, worker_close_data).await?;
        }

        Ok(())
    }
}
