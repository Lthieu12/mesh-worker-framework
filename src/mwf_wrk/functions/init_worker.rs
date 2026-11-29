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

impl MWFWrk {
    /// Requests initialization of a worker.
    ///
    /// The worker state changes to `Initializing` when the Init command is admitted to its
    /// normal command channel. This function only queues the command; it does not wait for
    /// `on_init()` to finish.
    ///
    /// A worker cannot call this function to initialize itself.
    ///
    /// # Arguments
    ///
    /// * `worker_id` - Identifier of the worker to initialize.
    /// * `init_data` - Application-defined data passed to the worker's `on_init()` callback.
    ///
    /// # Returns
    ///
    /// `Ok(())` if the Init command is queued, or an `MWFError` if the worker cannot be initialized.
    pub async fn init_worker<TInitData>(worker_id: &WorkerID, init_data: &TInitData) -> Result<(), MWFError>
    where
        TInitData: Clone + Send + Sync + 'static,
    {
        // Ensure MWF is initialized and the current worker is still registered, when called from a worker context.
        drop(MWF::validate_api_context()?);

        // A worker cannot initialize itself.
        if current_worker_id().as_ref() == Some(worker_id) {
            return Err(MWFError::Worker_CannotManageSelf);
        }

        // Retrieve the worker channel.
        // Only workers in the Created state can be initialized.
        let normal_sender_channel = {
            let mwf_data_guard = MWF_WRK_DATA.read().expect(MWFPanic::MWFWrkData_ReadLockPoisoned.message());
            let mwf_data = mwf_data_guard.as_ref().ok_or(MWFError::Framework_NotInitialized)?;

            let worker_state = mwf_data.worker_registry.get_worker_state(worker_id)?;
            if worker_state != WorkerState::Created {
                return Err(MWFError::Worker_AlreadyInitialized);
            }

            mwf_data.worker_registry.get_worker_normal_channel(worker_id)?
        };

        // Clone initialization data outside the registry lock.
        let init_data = MessageData::new(init_data);

        // Reserve channel capacity without holding the registry lock.
        // No timeout is required because an uninitialized worker cannot receive application messages.
        let permit = normal_sender_channel.reserve().await.map_err(|_| MWFError::Worker_ChannelClosed)?;

        // Revalidate the worker state and synchronize initialization with other worker operations.
        let mut mwf_data_guard = MWF_WRK_DATA.write().expect(MWFPanic::MWFWrkData_WriteLockPoisoned.message());
        let mwf_data = mwf_data_guard.as_mut().ok_or(MWFError::Framework_NotInitialized)?;

        let worker_state = mwf_data.worker_registry.get_worker_state(worker_id)?;
        if worker_state != WorkerState::Created {
            return Err(MWFError::Worker_AlreadyInitialized);
        }

        // Change the worker state to Initializing.
        mwf_data.worker_registry.set_worker_state(worker_id, WorkerState::Initializing)?;

        // Insert the Init command before releasing the registry lock.
        permit.send(WorkerCommandEnvelope::single(WorkerCommand::Init { init_data }));

        Ok(())
    }
}
