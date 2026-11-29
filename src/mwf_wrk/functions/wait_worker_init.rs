use super::super::MWFWrk;
use crate::mwf::MWFError;
use crate::mwf_wrk::types::WorkerID;

impl MWFWrk {
    /// Waits until the specified worker reaches the `Initialized` state.
    ///
    /// If the worker's `on_init()` callback fails, `MWFError::Worker_InitializationFailed` is
    /// returned.
    ///
    /// # Arguments
    ///
    /// * `worker_id` - Identifier of the worker whose initialization is being awaited.
    /// * `timeout_ms` - Optional timeout in milliseconds. `None` waits without an operation-level timeout.
    ///
    /// # Returns
    ///
    /// `Ok(())` when the worker reaches `Initialized`, or an `MWFError` if initialization fails
    /// or the optional timeout expires.
    pub async fn wait_worker_init(worker_id: &WorkerID, timeout_ms: Option<u64>) -> Result<(), MWFError> {
        MWFWrk::wait_worker_list_init(std::slice::from_ref(worker_id), timeout_ms).await
    }
}
