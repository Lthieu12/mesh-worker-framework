use super::super::MWFLog;
use crate::MWF;
use crate::mwf::MWFError;

impl MWFLog {
    /// Enables or disables terminal logging.
    ///
    /// When enabled, MWF starts a background task that prints new log events to the terminal.
    /// When disabled, the task is stopped and awaited after printing any remaining events.
    ///
    /// # Arguments
    ///
    /// * `enabled` - Whether terminal logging is enabled.
    ///
    /// # Returns
    ///
    /// `Ok(())` if the operation succeeds, or an `MWFError` if it fails.
    pub async fn set_log_terminal_enabled(enabled: bool) -> Result<(), MWFError> {
        // Ensure MWF is initialized and the current worker is still registered, when called from a worker context.
        drop(MWF::validate_api_context()?);

        MWFLog::set_log_terminal_enabled_internal(enabled).await
    }
}
