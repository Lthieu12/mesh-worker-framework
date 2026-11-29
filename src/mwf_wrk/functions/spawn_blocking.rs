use super::super::MWFWrk;
use crate::mwf::MWF;
use crate::mwf::MWFError;
use crate::worker_task::current_message_inheritance_context;
use crate::worker_task::current_worker_context;
use crate::worker_task::scope_worker_context;

impl MWFWrk {
    /// Executes blocking work without blocking the MWF asynchronous runtime.
    ///
    /// Typical uses include native DLL calls and CPU-intensive computations. The closure runs
    /// on Tokio's blocking thread pool, allowing the runtime to continue executing other MWF
    /// workers.
    ///
    /// When called from an MWF worker task, the current worker context and message inheritance
    /// context are made available while the closure executes.
    ///
    /// # Arguments
    ///
    /// * `f` - Blocking closure to execute on Tokio's blocking thread pool.
    ///
    /// # Returns
    ///
    /// The value returned by the closure, or `MWFError::BlockingTask_Failed` if the blocking task
    /// fails to join successfully.
    pub async fn spawn_blocking<F, R>(f: F) -> Result<R, MWFError>
    where
        F: FnOnce() -> R + Send + 'static,
        R: Send + 'static,
    {
        // Ensure MWF is initialized and the current worker is still registered, when called from a worker context.
        drop(MWF::validate_api_context()?);

        let worker_context = current_worker_context();
        let message_context = current_message_inheritance_context();

        tokio::task::spawn_blocking(move || match worker_context {
            Some(worker_context) => scope_worker_context(worker_context, message_context, f),
            None => f(),
        })
        .await
        .map_err(|e| MWFError::BlockingTask_Failed(anyhow::anyhow!(e)))
    }
}
