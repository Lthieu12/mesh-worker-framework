use super::super::MWFWrk;
use crate::channel::{WorkerCommand, WorkerCommandEnvelope};
use crate::mwf::MWF;
use crate::mwf::MWF_WRK_DATA;
use crate::mwf::MWFError;
use crate::mwf::MWFPanic;
use crate::mwf_wrk::types::MessageData;
use crate::mwf_wrk::types::WorkerID;
use crate::mwf_wrk::types::WorkerState;
use crate::worker_task::current_worker_id;
use std::time::Duration;

/// Restores the worker state to Initialized if the Close command is not queued.
struct WorkerCloseStateGuard {
    worker_id: WorkerID,
    committed: bool,
}

impl WorkerCloseStateGuard {
    fn new(worker_id: WorkerID) -> Self {
        Self { worker_id, committed: false }
    }

    fn commit(&mut self) {
        self.committed = true;
    }
}

impl Drop for WorkerCloseStateGuard {
    fn drop(&mut self) {
        if self.committed {
            return;
        }

        // Restore the worker state if the Close command was not queued.
        // Recover the lock even if it is poisoned to avoid panicking during Drop.
        let mut mwf_data_guard = match MWF_WRK_DATA.write() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };

        let Some(mwf_data) = mwf_data_guard.as_mut() else {
            return;
        };

        if matches!(mwf_data.worker_registry.get_worker_state(&self.worker_id), Ok(WorkerState::Closing)) {
            let _ = mwf_data.worker_registry.set_worker_state(&self.worker_id, WorkerState::Initialized);
        }
    }
}

impl MWFWrk {
    /// Requests closure of an initialized worker.
    ///
    /// The worker state changes to `Closing` before MWF waits for capacity in its normal command
    /// channel. The worker's configured `channel_reservation_timeout_ms` limits this wait.
    ///
    /// The Close command is queued in the normal command channel, after commands that were
    /// already admitted. The worker processes those commands before calling `on_close()`.
    ///
    /// This function only queues the Close command; it does not wait for `on_close()` to finish.
    /// A worker cannot call this function to close itself.
    ///
    /// If channel capacity cannot be reserved within the configured timeout, the worker state is
    /// restored to `Initialized` and an error is returned. If this future is cancelled before
    /// the Close command is queued, the worker state is also restored to `Initialized`.
    ///
    /// # Arguments
    ///
    /// * `worker_id` - Identifier of the worker to close.
    /// * `close_data` - Application-defined data passed to the worker's `on_close()` callback.
    ///
    /// # Returns
    ///
    /// `Ok(())` if the Close command is queued, or an `MWFError` if the worker cannot be closed or
    /// channel capacity cannot be reserved before the configured timeout.
    pub async fn close_worker<TCloseData>(worker_id: &WorkerID, close_data: &TCloseData) -> Result<(), MWFError>
    where
        TCloseData: Clone + Send + Sync + 'static,
    {
        // Ensure MWF is initialized and the current worker is still registered, when called from a worker context.
        drop(MWF::validate_api_context()?);

        // A worker cannot close itself.
        if current_worker_id().as_ref() == Some(worker_id) {
            return Err(MWFError::Worker_CannotManageSelf);
        }

        // Retrieve the worker channel and reservation timeout.
        // Only workers in the Initialized state can be closed.
        let (normal_sender_channel, timeout_ms) = {
            let mwf_data_guard = MWF_WRK_DATA.read().expect(MWFPanic::MWFWrkData_ReadLockPoisoned.message());
            let mwf_data = mwf_data_guard.as_ref().ok_or(MWFError::Framework_NotInitialized)?;

            let worker_state = mwf_data.worker_registry.get_worker_state(worker_id)?;
            if worker_state != WorkerState::Initialized {
                return Err(MWFError::Worker_NotInitialized);
            }

            let normal_sender_channel = mwf_data.worker_registry.get_worker_normal_channel(worker_id)?;
            let worker_configuration = mwf_data.worker_registry.get_worker_config(worker_id)?;

            (normal_sender_channel, worker_configuration.channel_reservation_timeout_ms)
        };

        // Clone closing data outside the registry lock.
        let close_data = MessageData::new(close_data);

        {
            let mut mwf_data_guard = MWF_WRK_DATA.write().expect(MWFPanic::MWFWrkData_WriteLockPoisoned.message());
            let mwf_data = mwf_data_guard.as_mut().ok_or(MWFError::Framework_NotInitialized)?;

            let worker_state = mwf_data.worker_registry.get_worker_state(worker_id)?;
            if worker_state != WorkerState::Initialized {
                return Err(MWFError::Worker_NotInitialized);
            }

            mwf_data.worker_registry.set_worker_state(worker_id, WorkerState::Closing)?;
        }

        // Create the rollback guard after releasing the registry lock.
        let mut close_state_guard = WorkerCloseStateGuard::new(worker_id.clone());

        // Reserve channel capacity without holding the registry lock.
        let reservation_result = tokio::time::timeout(Duration::from_millis(timeout_ms), normal_sender_channel.reserve()).await;

        // Handle the reservation result.
        let permit = match reservation_result {
            Ok(Ok(permit)) => permit,
            Ok(Err(_)) => return Err(MWFError::Worker_ChannelClosed),
            Err(_) => {
                return Err(MWFError::Worker_ChannelReservationTimeout { worker_id: worker_id.clone(), timeout_ms });
            }
        };

        // Revalidate the worker state and synchronize shutdown with other worker operations.
        let mut mwf_data_guard = MWF_WRK_DATA.write().expect(MWFPanic::MWFWrkData_WriteLockPoisoned.message());
        let mwf_data = mwf_data_guard.as_mut().ok_or(MWFError::Framework_NotInitialized)?;

        let worker_state = mwf_data.worker_registry.get_worker_state(worker_id)?;
        if worker_state != WorkerState::Closing {
            return Err(MWFError::Worker_NotInitialized);
        }

        // Insert the Close command before releasing the registry lock.
        permit.send(WorkerCommandEnvelope::single(WorkerCommand::Close { close_data }));

        // Prevent the guard from restoring the worker state.
        close_state_guard.commit();

        Ok(())
    }
}
