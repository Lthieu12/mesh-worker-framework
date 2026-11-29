use super::super::MWFWrk;
use crate::mwf::MWF;
use crate::mwf::MWFError;
use crate::mwf_wrk::types::EntityID;
use crate::mwf_wrk::types::WorkerID;

impl MWFWrk {
    /// Returns the IDs of the direct child workers currently associated with an entity.
    ///
    /// The returned vector is a snapshot taken when the function is called.
    ///
    /// # Arguments
    ///
    /// * `entity_id` - Entity whose direct child worker IDs are requested.
    ///
    /// # Returns
    ///
    /// A snapshot of the direct child worker IDs, or an `MWFError` if the entity is invalid or MWF is not initialized.
    pub fn get_children_ids(entity_id: &EntityID) -> Result<Vec<WorkerID>, MWFError> {
        // Ensure MWF is initialized and the current worker is still registered, when called from a worker context.
        let mwf_wrk_data_guard = MWF::validate_api_context()?;

        // Validate the entity identifier.
        if !entity_id.is_valid() {
            return Err(MWFError::Entity_Invalid { entity_id: entity_id.clone() });
        }
        let mwf_data = mwf_wrk_data_guard.as_ref().ok_or(MWFError::Framework_NotInitialized)?;

        mwf_data.worker_registry.get_children_ids(entity_id)
    }
}
