use crate::mwf_wrk::types::WorkerState;

/// Current status of a worker within the framework.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WorkerStatus {
    /// Current lifecycle state of the worker.
    pub worker_state: WorkerState,
    /// Number of occupied normal channel slots, including queued commands and outstanding capacity reservations.
    pub normal_channel_size: usize,
    /// Maximum number of commands that can be queued in the normal channel.
    pub normal_channel_capacity: usize,
    /// Number of occupied priority channel slots, including queued commands and outstanding capacity reservations.
    pub priority_channel_size: usize,
    /// Maximum number of commands that can be queued in the priority channel.
    pub priority_channel_capacity: usize,
    /// Maximum time in milliseconds to wait for sufficient channel capacity when sending
    /// messages or requesting worker closure.
    pub channel_reservation_timeout_ms: u64,
}
