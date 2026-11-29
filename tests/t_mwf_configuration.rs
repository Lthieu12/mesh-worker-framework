//! Integration tests for MWF startup configuration.
//!
//! Test scenarios:
//!
//! - `test_mwf_rejects_invalid_configuration`:
//!   - Verify that zero normal worker channel capacity is rejected.
//!   - Verify that zero priority worker channel capacity is rejected.
//!   - Verify that zero error event buffer capacity is rejected.
//!   - Verify that zero log event buffer capacity is rejected.
//!   - Verify that log file maximum sizes below 1024 bytes are rejected.
//!   - Verify that rejected configurations do not partially initialize MWF.
//!   - Verify that the minimum valid log file size of 1024 bytes is accepted.
//!   - Verify that MWF can be initialized successfully after rejecting invalid configurations.
//!   - Verify that zero worker channel reservation timeout is rejected.

use mwf::*;
use serial_test::serial;

// MWF uses a global runtime instance.
// Integration tests must run serially.
#[tokio::test(flavor = "multi_thread")]
#[serial]
async fn test_mwf_rejects_invalid_configuration() {
    assert!(!MWF::is_initialized());

    let mut invalid_configurations = Vec::new();

    // Normal worker channel capacity must be greater than zero.
    let mut configuration = MWFConfig::default();
    configuration.worker_default_config.normal_channel_capacity = 0;
    configuration.log_file_path = None;
    invalid_configurations.push(("worker_normal_channel_capacity", configuration));

    // Priority worker channel capacity must be greater than zero.
    let mut configuration = MWFConfig::default();
    configuration.worker_default_config.priority_channel_capacity = 0;
    configuration.log_file_path = None;
    invalid_configurations.push(("worker_priority_channel_capacity", configuration));

    // Default worker channel reservation timeout must be greater than zero.
    let mut configuration = MWFConfig::default();
    configuration.worker_default_config.channel_reservation_timeout_ms = 0;
    configuration.log_file_path = None;
    invalid_configurations.push(("worker_channel_reservation_timeout_ms", configuration));

    // Error event buffer capacity must be greater than zero.
    let mut configuration = MWFConfig::default();
    configuration.error_event_buffer_capacity = 0;
    configuration.log_file_path = None;
    invalid_configurations.push(("error_event_buffer_capacity", configuration));

    // Log event buffer capacity must be greater than zero.
    let mut configuration = MWFConfig::default();
    configuration.log_event_buffer_capacity = 0;
    configuration.log_file_path = None;
    invalid_configurations.push(("log_event_buffer_capacity", configuration));

    // Log file maximum size must be at least 1024 bytes.
    let mut configuration = MWFConfig::default();
    configuration.log_file_max_size_bytes = 1023;
    configuration.log_file_path = None;
    invalid_configurations.push(("log_file_max_size_bytes", configuration));

    // Every invalid configuration must be rejected without initializing MWF.
    for (field_name, configuration) in invalid_configurations {
        let result = MWF::init_with_config(configuration);

        assert!(matches!(result, Err(MWFError::Framework_InvalidConfiguration)), "Invalid configuration for {field_name} was not rejected: {result:?}");

        assert!(!MWF::is_initialized(), "MWF was initialized after rejecting {field_name}");
    }

    // The minimum valid log file size must be accepted.
    let mut valid_configuration = MWFConfig::default();
    valid_configuration.log_file_path = None;
    valid_configuration.log_file_max_size_bytes = 1024;

    MWF::init_with_config(valid_configuration).unwrap();

    assert!(MWF::is_initialized());

    let actual_configuration = MWF::get_config().unwrap();

    assert_eq!(actual_configuration.log_file_max_size_bytes, 1024);
    assert_eq!(actual_configuration.log_file_path, None);

    // Cleanly shut down the framework.
    MWF::close().unwrap();

    assert!(!MWF::is_initialized());
}
