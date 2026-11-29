use super::super::MWFErr;
use crate::MWF;
use crate::mwf::MWFError;
use crate::mwf_wrk::types::EntityID;

impl MWFErr {
    /// Records an application-defined error event in MWFErr.
    ///
    /// The error is associated with the supplied source entity and becomes available through
    /// `MWFErr::wait_error()` and the error list APIs.
    ///
    /// # Arguments
    ///
    /// * `error_source` - Entity associated with the error event.
    /// * `error` - Application error to record.
    ///
    /// # Returns
    ///
    /// `Ok(())` if the operation succeeds, or an `MWFError` if it fails.
    pub fn add_error(error_source: &EntityID, error: &anyhow::Error) -> Result<(), MWFError> {
        // Ensure MWF is initialized and the current worker is still registered, when called from a worker context.
        drop(MWF::validate_api_context()?);

        // Validate the entity identifier.
        if !error_source.is_valid() {
            return Err(MWFError::Entity_Invalid { entity_id: error_source.clone() });
        }
        MWFErr::add_error_internal(error_source, None, error)
    }
}
