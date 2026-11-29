use super::super::MWFWrk;
use crate::mwf::MWFError;
use crate::mwf_wrk::types::WorkerID;

impl MWFWrk {
    /// Waits until the specified worker is no longer registered with MWF.
    ///
    /// A normal closure completes `on_close()` before the worker is removed. An aborted worker
    /// is removed without waiting for its task to terminate; code blocked in synchronous operations
    /// or native DLL calls may continue running.
    ///
    /// # Arguments
    ///
    /// * `worker_id` - Identifier of the worker whose closure is being awaited.
    /// * `timeout_ms` - Optional timeout in milliseconds. `None` waits without an operation-level timeout.
    ///
    /// # Returns
    ///
    /// `Ok(())` when the worker is no longer registered, or an `MWFError` if closure fails or the
    /// optional timeout expires.
    pub async fn wait_worker_close(worker_id: &WorkerID, timeout_ms: Option<u64>) -> Result<(), MWFError> {
        MWFWrk::wait_worker_list_close(std::slice::from_ref(worker_id), timeout_ms).await
    }
}
