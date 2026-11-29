use super::TimestampFormat::LocalTime;
use super::{TimestampFormat, WorkerDefaultConfiguration};
use std::path::PathBuf;

/// Configuration options for the MWF framework.
///
/// Worker-specific default parameters are grouped in
/// [`WorkerDefaultConfiguration`].
///
/// It is recommended to use `..Default::default()` when creating a
/// configuration to ensure compatibility with future configuration fields.
///
/// # Example
///
/// ```rust,ignore
/// let configuration = MWFConfiguration {
///     worker_default_configuration: WorkerDefaultConfiguration {
///         normal_channel_capacity: 100,
///         ..Default::default()
///     },
///     ..Default::default()
/// };
/// ```
#[derive(Debug, Clone)]
pub struct MWFConfiguration {
    /// Timestamp format used by MWF.
    pub timestamp_format: TimestampFormat,

    /// Capacity of the MWFErr circular buffer (must be >= 1).
    pub error_event_buffer_capacity: usize,

    /// Capacity of the MWFLog circular buffer (must be >= 1).
    pub log_event_buffer_capacity: usize,

    /// Path to the MWF log file.
    ///
    /// By default, MWF creates a log file next to the executable.
    /// Set to `None` to disable file logging and prevent the log file from being created.
    pub log_file_path: Option<PathBuf>,

    /// Maximum log file size in bytes before file logging is disabled (must be >= 1024).
    pub log_file_max_size_bytes: u64,

    /// Default configuration applied to workers.
    pub worker_default_configuration: WorkerDefaultConfiguration,
}

impl Default for MWFConfiguration {
    fn default() -> Self {
        let mut log_file_path = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("mwf.exe"));
        log_file_path.set_file_name("mwf.log");

        let log_file_max_size_bytes = 10 * 1024 * 1024;

        Self { timestamp_format: LocalTime, error_event_buffer_capacity: 100, log_event_buffer_capacity: 500, log_file_path: Some(log_file_path), log_file_max_size_bytes, worker_default_configuration: WorkerDefaultConfiguration::default() }
    }
}
