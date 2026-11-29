use crate::mwf::{MWFConfig, MWFInstanceID, WorkerDefaultConfig};
use crate::worker_registry::Registry;

/// Internal MWFWrk runtime data.
#[derive(Debug)]
pub(crate) struct WorkerData {
    /// Registered workers and creation relationships.
    pub(crate) worker_registry: Registry,

    /// Default configuration applied to workers.
    pub(crate) worker_default_configuration: WorkerDefaultConfig,
}

impl WorkerData {
    /// Create a new MWF runtime instance.
    pub(crate) fn new(mwf_configuration: &MWFConfig, mwf_instance_id: MWFInstanceID) -> Self {
        Self { worker_registry: Registry::new(mwf_instance_id), worker_default_configuration: mwf_configuration.worker_default_configuration.clone() }
    }
}
