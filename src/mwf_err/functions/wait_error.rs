use super::super::ErrorInstanceID;
use super::super::ErrorList;
use super::super::MWFErr;
use crate::MWF;
use crate::mwf::MWF_INSTANCE_COUNTER;
use crate::mwf::MWFError;
use std::sync::atomic::Ordering;

impl MWFErr {
    /// Waits for new error events belonging to the current MWF instance.
    ///
    /// If `last_error_instance_id` is `None`, all error events currently stored in the instance
    /// are returned. If an ID is provided, only events with a greater ID are returned.
    ///
    /// Matching events are returned immediately. Otherwise, the function waits for a new
    /// notification. If the MWF instance is closed while the wait is pending, the function
    /// returns `Ok(None)` and does not switch to a later MWF instance.
    ///
    /// Error instance IDs restart for each MWF instance. After reinitializing MWF, start a new
    /// retrieval sequence with `None` rather than reusing an ID from the previous instance.
    ///
    /// # Arguments
    ///
    /// * `last_error_instance_id` - Optional ID of the last error event already retrieved. `None`
    ///   retrieves all currently stored events.
    ///
    /// # Returns
    ///
    /// `Ok(Some(ErrorList))` when matching events are available, `Ok(None)` if the MWF instance
    /// closes while waiting, or an `MWFError` if the call cannot start or fails.
    pub async fn wait_error(last_error_instance_id: Option<ErrorInstanceID>) -> Result<Option<ErrorList>, MWFError> {
        let mwf_wrk_data_guard = MWF::validate_api_context()?;
        let mwf_instance_counter = MWF_INSTANCE_COUNTER.load(Ordering::Relaxed);
        drop(mwf_wrk_data_guard);

        match MWFErr::wait_error_internal(mwf_instance_counter, last_error_instance_id).await {
            Ok(error_list) => Ok(Some(error_list)),
            Err(MWFError::Framework_NotInitialized) => Ok(None),
            Err(error) => Err(error),
        }
    }
}
