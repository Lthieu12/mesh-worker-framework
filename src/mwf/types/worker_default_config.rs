/// Default configuration applied to workers spawned without a worker-specific [`crate::WorkerConfig`].
///
/// The default values are 50 normal channel slots, 10 priority channel slots, and a
/// channel reservation timeout of 1,000 milliseconds.
///
/// The reservation timeout limits how long message sends and worker closure requests wait
/// for sufficient channel capacity. It does not limit the time spent executing worker callbacks.
///
/// It is recommended to use `..Default::default()` when overriding only some fields.
#[derive(Debug, Clone)]
pub struct WorkerDefaultConfig {
    /// Capacity of the normal worker command channel (must be >= 1).
    pub normal_channel_capacity: usize,

    /// Capacity of the priority worker command channel (must be >= 1).
    pub priority_channel_capacity: usize,

    /// Maximum time in milliseconds to wait for sufficient channel capacity when sending
    /// messages or requesting worker closure (must be >= 1).
    pub channel_reservation_timeout_ms: u64,
}

impl Default for WorkerDefaultConfig {
    fn default() -> Self {
        Self { normal_channel_capacity: 50, priority_channel_capacity: 10, channel_reservation_timeout_ms: 1000 }
    }
}
