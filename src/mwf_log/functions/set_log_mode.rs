use super::super::LogMode;
use super::super::MWFLog;
use crate::MWF;
use crate::mwf::MWF_LOG_DATA;
use crate::mwf::MWF_LOG_MODE;
use crate::mwf::MWFError;
use crate::mwf::MWFPanic;
use crate::mwf_wrk::types::WorkerID;
use std::sync::atomic::Ordering;

impl MWFLog {
    /// Changes the current MWF logging mode.
    ///
    /// When `log_mode` is `LogMode::LogSelected` and `logged_worker_list` is `Some`, the supplied
    /// list replaces the current selection. When `logged_worker_list` is `None`, the existing
    /// selection is kept unchanged.
    ///
    /// # Arguments
    ///
    /// * `log_mode` - Logging mode to activate.
    /// * `logged_worker_list` - Optional worker selection. `Some` replaces the current selection;
    ///   `None` keeps it unchanged.
    ///
    /// # Returns
    ///
    /// `Ok(())` if the operation succeeds, or an `MWFError` if it fails.
    pub fn set_log_mode(log_mode: LogMode, logged_worker_list: Option<Vec<WorkerID>>) -> Result<(), MWFError> {
        // Ensure MWF is initialized and the current worker is still registered, when called from a worker context.
        drop(MWF::validate_api_context()?);

        let mut mwf_log_data_guard = MWF_LOG_DATA.write().expect(MWFPanic::MWFLogData_WriteLockPoisoned.message());
        let mwf_log_data = mwf_log_data_guard.as_mut().ok_or(MWFError::Framework_NotInitialized)?;

        MWF_LOG_MODE.store(log_mode as u8, Ordering::Relaxed);

        if let Some(logged_worker_list) = logged_worker_list {
            mwf_log_data.logged_worker_list = logged_worker_list;
        }

        drop(mwf_log_data_guard);
        Ok(())
    }
}
