use crate::mwf::WorkerDefaultConfiguration;

/// Configuration specific to a worker.
///
/// Values can be customized independently for each worker.
/// It is recommended to use `..Default::default()` when overriding only some fields.
#[derive(Debug, Clone)]
pub struct WorkerConfiguration {
    /// Capacity of the normal worker event queue (must be >= 1).
    pub normal_channel_capacity: usize,

    /// Capacity of the priority worker event queue (must be >= 1).
    pub priority_channel_capacity: usize,

    /// Maximum time in milliseconds to wait for channel capacity when the channel is full (must be >= 1).
    pub channel_reservation_timeout_ms: u64,
}

impl Default for WorkerConfiguration {
    fn default() -> Self {
        Self::from(WorkerDefaultConfiguration::default())
    }
}

impl From<WorkerDefaultConfiguration> for WorkerConfiguration {
    fn from(configuration: WorkerDefaultConfiguration) -> Self {
        Self { normal_channel_capacity: configuration.normal_channel_capacity, priority_channel_capacity: configuration.priority_channel_capacity, channel_reservation_timeout_ms: configuration.channel_reservation_timeout_ms }
    }
}
