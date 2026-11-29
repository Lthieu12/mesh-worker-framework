use super::super::MWFErr;
use crate::MWF;
use crate::mwf::MWFError;

impl MWFErr {
    /// Enables or disables terminal error logging.
    ///
    /// When enabled, MWF starts a background task that prints new error events to the terminal.
    /// When disabled, the task is stopped and awaited after printing any remaining events.
    ///
    /// # Arguments
    ///
    /// * `enabled` - Whether terminal error logging is enabled.
    ///
    /// # Returns
    ///
    /// `Ok(())` if the operation succeeds, or an `MWFError` if it fails.
    pub async fn set_error_terminal_enabled(enabled: bool) -> Result<(), MWFError> {
        // Ensure MWF is initialized and the current worker is still registered, when called from a worker context.
        drop(MWF::validate_api_context()?);

        MWFErr::set_error_terminal_enabled_internal(enabled).await
    }
}
