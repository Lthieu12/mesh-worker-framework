use super::super::MWFLog;
use crate::MWF;
use crate::mwf::MWF_LOG_DATA;
use crate::mwf::MWFError;
use crate::mwf::MWFPanic;
use std::path::PathBuf;

impl MWFLog {
    /// Returns whether file logging is enabled and the configured log file path.
    ///
    /// The returned tuple contains the enabled state followed by the configured path. The
    /// path may be `None` when file logging was not configured.
    ///
    /// # Arguments
    ///
    /// None.
    ///
    /// # Returns
    ///
    /// A tuple containing the file-logging enabled state and configured path, or an `MWFError`
    /// if MWF is not initialized.
    pub fn get_log_file_status() -> Result<(bool, Option<PathBuf>), MWFError> {
        // Ensure MWF is initialized and the current worker is still registered, when called from a worker context.
        drop(MWF::validate_api_context()?);

        let mwf_log_data_guard = MWF_LOG_DATA.read().expect(MWFPanic::MWFLogData_ReadLockPoisoned.message());

        let logging_data = mwf_log_data_guard.as_ref().ok_or(MWFError::Framework_NotInitialized)?;

        Ok((logging_data.log_file_enabled, logging_data.log_file_path.clone()))
    }
}
