use super::super::MWFWrk;
use crate::MWFLog;
use crate::mwf::MWF;
use crate::mwf::MWF_WRK_CLOSE_NOTIFY;
use crate::mwf::MWF_WRK_DATA;
use crate::mwf::MWF_WRK_INIT_NOTIFY;
use crate::mwf::MWFError;
use crate::mwf::MWFPanic;
use crate::mwf_log::LogAction;
use crate::mwf_log::LogStatus;
use crate::mwf_wrk::types::WorkerID;
use std::time::Instant;

impl MWFWrk {
    /// Aborts the specified workers.
    ///
    /// Duplicate worker IDs are ignored; each unique worker is processed once.
    ///
    /// Aborting requests cancellation of each worker task and removes the worker from MWF
    /// without waiting for the task to terminate. A task blocked in synchronous code or a native
    /// DLL call may continue executing, and resources owned by code that remains blocked may not
    /// be released.
    ///
    /// Errors encountered while processing the list do not prevent the remaining workers from
    /// being processed. The first encountered error is returned after all requested workers have
    /// been processed.
    ///
    /// A worker that continues executing after MWF is reinitialized may still emit log or error
    /// events into the new MWF instance. Its original worker ID remains available to identify
    /// the source of those events.
    ///
    /// # Arguments
    ///
    /// * `worker_ids` - Worker identifiers to abort. Duplicate IDs are ignored.
    ///
    /// # Returns
    ///
    /// `Ok(())` if all requested workers are processed without an error. Otherwise, the first
    /// encountered `MWFError` is returned after the remaining workers have also been processed.
    pub fn abort_worker_list(worker_ids: &[WorkerID]) -> Result<(), MWFError> {
        // Ensure MWF is initialized and the current worker is still registered, when called from a worker context.
        drop(MWF::validate_api_context()?);

        let worker_ids = Self::deduplicate_worker_ids(worker_ids);

        let mut first_error: Option<MWFError> = None;
        let mut worker_action_list = Vec::with_capacity(worker_ids.len());

        let mut mwf_data_guard = MWF_WRK_DATA.write().expect(MWFPanic::MWFWrkData_WriteLockPoisoned.message());
        let mwf_data = mwf_data_guard.as_mut().ok_or(MWFError::Framework_NotInitialized)?;

        // Request cancellation of all worker tasks.
        for worker_id in &worker_ids {
            let action_start_timer = Instant::now();

            match mwf_data.worker_registry.take_join_handle(worker_id) {
                Ok(join_handle) => {
                    // Request immediate cancellation without waiting for task termination.
                    join_handle.abort();
                }
                Err(error) => {
                    // Keep processing the remaining workers.
                    let _ = MWFLog::add_log(action_start_timer, worker_id, LogAction::WorkerAbort, LogStatus::Error);

                    if first_error.is_none() {
                        first_error = Some(error);
                    }
                }
            }

            worker_action_list.push((worker_id.clone(), action_start_timer));
        }

        // Remove all targeted workers from the Registry, regardless of cancellation results.
        for (worker_id, action_start_timer) in &worker_action_list {
            match mwf_data.worker_registry.remove_worker(worker_id) {
                Ok(()) => {
                    let _ = MWFLog::add_log(*action_start_timer, worker_id, LogAction::WorkerAbort, LogStatus::Ok);
                    let _ = MWFLog::remove_logged_worker(worker_id);
                }
                Err(error) => {
                    let _ = MWFLog::add_log(*action_start_timer, worker_id, LogAction::WorkerAbort, LogStatus::Error);

                    if first_error.is_none() {
                        first_error = Some(error);
                    }
                }
            }
        }

        drop(mwf_data_guard);

        // Wake up all waiters interested in worker initialization and shutdown events.
        MWF_WRK_CLOSE_NOTIFY.notify_waiters();
        MWF_WRK_INIT_NOTIFY.notify_waiters();

        match first_error {
            Some(error) => Err(error),
            None => Ok(()),
        }
    }
}
