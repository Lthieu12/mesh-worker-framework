use crate::mwf::WorkerDefaultConfig;

/// Configuration specific to a worker.
///
/// Values can be customized independently for each worker and are applied when using
/// `MWFWrk::spawn_worker_with_config()`. The default values are 50 normal channel slots,
/// 10 priority channel slots, and a channel reservation timeout of 1,000 milliseconds.
///
/// The reservation timeout limits how long message sends and worker closure requests wait
/// for sufficient channel capacity. It does not limit the time spent executing worker callbacks.
///
/// It is recommended to use `..Default::default()` when overriding only some fields.
#[derive(Debug, Clone)]
pub struct WorkerConfig {
    /// Capacity of the normal worker command channel (must be >= 1).
    pub normal_channel_capacity: usize,

    /// Capacity of the priority worker command channel (must be >= 1).
    pub priority_channel_capacity: usize,

    /// Maximum time in milliseconds to wait for sufficient channel capacity when sending
    /// messages or requesting worker closure (must be >= 1).
    pub channel_reservation_timeout_ms: u64,
}

impl Default for WorkerConfig {
    fn default() -> Self {
        Self::from(WorkerDefaultConfig::default())
    }
}

impl From<WorkerDefaultConfig> for WorkerConfig {
    fn from(configuration: WorkerDefaultConfig) -> Self {
        Self { normal_channel_capacity: configuration.normal_channel_capacity, priority_channel_capacity: configuration.priority_channel_capacity, channel_reservation_timeout_ms: configuration.channel_reservation_timeout_ms }
    }
}
