use super::super::MWFWrk;
use crate::mwf::MWF;
use crate::mwf::MWF_WRK_DATA;
use crate::mwf::MWF_WRK_INIT_NOTIFY;
use crate::mwf::MWFError;
use crate::mwf::MWFPanic;
use crate::mwf_wrk::types::WorkerID;
use crate::mwf_wrk::types::WorkerState;
use crate::worker_task::current_worker_id;

impl MWFWrk {
    /// Waits until all specified workers have reached the `Initialized` state.
    ///
    /// Duplicate worker IDs are ignored. If any worker's `on_init()` callback fails,
    /// `MWFError::Worker_InitializationFailed` is returned. A worker cannot wait for its own
    /// initialization.
    ///
    /// # Arguments
    ///
    /// * `worker_ids` - Worker identifiers whose initialization is being awaited. Duplicate IDs are ignored.
    /// * `timeout_ms` - Optional timeout in milliseconds. `None` waits without an operation-level timeout.
    ///
    /// # Returns
    ///
    /// `Ok(())` when all workers are initialized, or an `MWFError` if any initialization fails,
    /// the current worker is included in the list, or the optional timeout expires.
    pub async fn wait_worker_list_init(worker_ids: &[WorkerID], timeout_ms: Option<u64>) -> Result<(), MWFError> {
        // Ensure MWF is initialized and the current worker is still registered, when called from a worker context.
        drop(MWF::validate_api_context()?);

        let worker_ids = Self::deduplicate_worker_ids(worker_ids);

        // A worker cannot wait for its own initialization.
        if let Some(current_id) = current_worker_id() {
            if worker_ids.contains(&current_id) {
                return Err(MWFError::Worker_CannotWaitForSelf);
            }
        }

        let wait_future = async {
            loop {
                // Register interest in the next initialization event
                // before checking worker states to avoid lost notifications.
                let init_notify = MWF_WRK_INIT_NOTIFY.notified();
                tokio::pin!(init_notify);
                init_notify.as_mut().enable();

                // Read Registry state under a short-lived lock.
                //
                // The lock must be released before awaiting the
                // next notification.
                let (all_init_finished, one_init_failed) = {
                    let mwf_wrk_data_guard = MWF_WRK_DATA.read().expect(MWFPanic::MWFWrkData_ReadLockPoisoned.message());
                    let mwf_data = mwf_wrk_data_guard.as_ref().ok_or(MWFError::Framework_NotInitialized)?;

                    let mut all_init_finished = true;
                    let mut one_init_failed = false;

                    // Initialization is complete only when all workers
                    // have reached the Initialized or InitFailed state.
                    for worker_id in &worker_ids {
                        match mwf_data.worker_registry.get_worker_state(worker_id)? {
                            WorkerState::Initialized => {}

                            WorkerState::InitFailed => {
                                one_init_failed = true;
                            }

                            _ => {
                                all_init_finished = false;
                            }
                        }
                    }

                    (all_init_finished, one_init_failed)
                };

                if all_init_finished {
                    if one_init_failed {
                        return Err(MWFError::Worker_InitializationFailed);
                    }

                    return Ok(());
                }

                // Wait for the next worker initialization event.
                init_notify.await;
            }
        };

        match timeout_ms {
            Some(timeout_ms) => tokio::time::timeout(std::time::Duration::from_millis(timeout_ms), wait_future).await.map_err(|_| MWFError::Operation_Timeout)?,
            None => wait_future.await,
        }
    }
}
