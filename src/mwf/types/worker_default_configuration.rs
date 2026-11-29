/// Default configuration applied to workers when no worker-specific configuration is supplied.
///
/// It is recommended to use `..Default::default()` when overriding only some fields.
#[derive(Debug, Clone)]
pub struct WorkerDefaultConfiguration {
    /// Capacity of normal worker event queues (must be >= 1).
    pub normal_channel_capacity: usize,

    /// Capacity of priority worker event queues (must be >= 1).
    pub priority_channel_capacity: usize,

    /// Maximum time in milliseconds to wait for channel capacity when the channel is full (must be >= 1).
    pub channel_reservation_timeout_ms: u64,
}

impl Default for WorkerDefaultConfiguration {
    fn default() -> Self {
        Self { normal_channel_capacity: 50, priority_channel_capacity: 10, channel_reservation_timeout_ms: 1000 }
    }
}
