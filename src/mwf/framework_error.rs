//! Framework error definitions.
//!
//! This file contains all errors that can be returned by MWF public APIs.

use std::error::Error;
use std::fmt;

use crate::mwf_wrk::types::MessageID;
use crate::mwf_wrk::types::{EntityID, WorkerID, WorkerTypeID};

/// Errors returned by MWF functions.
///
/// Naming convention:
/// - Category_Error
/// - Examples:
///   - Framework_NotInitialized
///   - Worker_NotFound
///   - Worker_ChannelClosed
#[derive(Debug)]
#[allow(non_camel_case_types)]
#[non_exhaustive]
pub enum MWFError {
    /// The operation timed out.
    Operation_Timeout,

    /// The framework requires a multi-threaded Tokio runtime.
    Framework_InvalidTokioRuntime,

    /// The provided framework configuration is invalid.
    Framework_InvalidConfiguration,

    /// The framework has not been initialized.
    Framework_NotInitialized,

    /// The framework is already initialized.
    Framework_AlreadyInitialized,

    /// The framework shutdown failed: one or more workers are still running.
    Framework_CannotClose_WorkersStillRunning,

    /// This function is not available from an MWF worker context.
    Framework_FunctionNotAvailableFromWorkerContext,

    /// The worker configuration contains invalid values.
    Worker_InvalidConfiguration,

    /// The worker type identifier is invalid.
    WorkerType_Invalid {
        worker_type_id: WorkerTypeID,
    },

    /// The requested worker type was not found.
    /// Internal registry lookup error.
    WorkerType_NotFound,

    /// WorkerTypeID is already used by another worker type.
    WorkerType_DuplicateWorkerTypeID,

    /// The requested worker type is already registered.
    WorkerType_AlreadyRegistered,

    /// The requested worker type has not been registered.
    /// Public API error.
    WorkerType_NotRegistered,

    /// A worker failed during its initialization.
    Worker_InitializationFailed,

    /// The requested worker was not found.
    Worker_NotFound,

    /// A worker failed during its closing.
    Worker_CloseFailed,

    /// A worker communication channel is closed.
    Worker_ChannelClosed,

    /// A timeout occurred while waiting to reserve channel capacity for a worker.
    Worker_ChannelReservationTimeout {
        worker_id: WorkerID,
        timeout_ms: u64,
    },

    /// The requested worker already exists.
    Worker_AlreadyExists,

    /// The requested worker is already initialized.
    Worker_AlreadyInitialized,

    /// The requested worker has not been initialized.
    Worker_NotInitialized,

    /// A worker has panicked.
    Worker_Panicked(anyhow::Error),

    /// Error returned by a worker while processing
    /// a message sent through send_message_and_wait.
    Worker_MessageError(anyhow::Error),

    /// A worker cannot initialize or close itself.
    Worker_CannotManageSelf,

    /// A worker cannot wait for itself.
    Worker_CannotWaitForSelf,

    /// The worker already has an active message wait.
    Worker_AlreadyWaiting {
        sender_id: WorkerID,
        waiting_receiver_id: WorkerID,
        waiting_message_id: MessageID,
    },

    /// The requested wait would create a deadlock cycle.
    Worker_WaitWouldDeadlock {
        sender_id: WorkerID,
        waiting_receiver_id: WorkerID,
        waiting_message_id: MessageID,
        wait_chain: Vec<WorkerID>,
    },

    /// The current execution is not associated with an MWF worker task.
    Worker_CurrentContextUnavailable,

    // The number of data entries must match the number of worker IDs.
    Worker_DataCountMismatch,

    /// The entity identifier is invalid.
    Entity_Invalid {
        entity_id: EntityID,
    },

    /// The requested father worker was not found.
    ParentWorker_NotFound,

    /// The message identifier is invalid.
    Message_Invalid {
        message_id: MessageID,
    },

    /// The MessageInstanceID counter has reached its maximum value
    /// and can no longer generate unique identifiers.
    Message_InstanceIDExhausted,

    /// The MessageData type mismatch.
    Message_DataTypeMismatch {
        expected_type: &'static str,
        actual_type: &'static str,
    },

    /// The message batch exceeds the capacity of the worker channel.
    Messages_ExceedsChannelCapacity {
        message_count: usize,
        channel_capacity: usize,
    },

    /// The number of message IDs does not match the number of message data entries.
    Messages_DataCountMismatch {
        message_id_count: usize,
        message_data_count: usize,
    },

    /// The message wait registry contains an inconsistent state.
    MessageWait_RegistryInconsistent,

    /// The MessageFlowID counter has reached its maximum value
    /// and can no longer generate unique identifiers.
    MessageFlow_InstanceIDExhausted,

    /// The message flow registry contains an inconsistent state.
    MessageFlow_RegistryInconsistent,

    /// The current worker has no active message flow to complete.
    MessageFlow_NotActive,

    /// The worker task terminated while message flows were still active.
    MessageFlow_WorkerTaskTerminated {
        worker_id: WorkerID,
    },

    /// The ErrorInstanceID counter has reached its maximum value
    /// and can no longer generate unique identifiers.
    Error_InstanceIDExhausted,

    /// The LoggingInstanceID counter has reached its maximum value
    /// and can no longer generate unique identifiers.
    Logging_InstanceIDExhausted,

    /// Invalid log file path.
    Logging_LogFileInvalidPath,

    /// Log file path is not configured.
    Logging_LogFileNotConfigured,

    /// Failed to access log file.
    Logging_LogFileAccessFailed(anyhow::Error),

    /// Blocking task execution failed.
    BlockingTask_Failed(anyhow::Error),
}

/// Human-readable representation of FrameworkError.
impl fmt::Display for MWFError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            MWFError::Operation_Timeout => write!(f, "The operation timed out."),

            MWFError::Framework_InvalidTokioRuntime => {
                write!(f, "The framework requires a multi-threaded Tokio runtime. Try #[tokio::main] or configure your Tokio runtime with the \"multi_thread\" flavor.")
            }

            MWFError::Framework_InvalidConfiguration => {
                write!(f, "The provided framework configuration is invalid.")
            }

            MWFError::Framework_NotInitialized => {
                write!(f, "The framework has not been initialized.")
            }

            MWFError::Framework_AlreadyInitialized => {
                write!(f, "The framework is already initialized.")
            }

            MWFError::Framework_CannotClose_WorkersStillRunning => {
                write!(f, "The framework shutdown failed: one or more workers are still running.")
            }

            MWFError::Framework_FunctionNotAvailableFromWorkerContext => {
                write!(f, "This function is not available from an MWF worker context.")
            }

            MWFError::Worker_InvalidConfiguration => {
                write!(f, "The provided worker configuration is invalid.")
            }

            MWFError::WorkerType_Invalid { worker_type_id } => {
                write!(f, "The worker type identifier is invalid (WorkerTypeID: '{worker_type_id}').")
            }

            MWFError::WorkerType_NotFound => {
                write!(f, "The requested worker type was not found.")
            }

            MWFError::WorkerType_DuplicateWorkerTypeID => {
                write!(f, "WorkerTypeID is already used by another worker type.")
            }

            MWFError::WorkerType_AlreadyRegistered => {
                write!(f, "The requested worker type is already registered.")
            }

            MWFError::WorkerType_NotRegistered => {
                write!(f, "The requested worker type has not been registered.")
            }

            MWFError::Worker_InitializationFailed => {
                write!(f, "A worker failed during its initialization.")
            }

            MWFError::Worker_NotFound => write!(f, "The requested worker was not found."),

            MWFError::Worker_CloseFailed => write!(f, "A worker failed during its closing."),

            MWFError::Worker_ChannelClosed => {
                write!(f, "A worker communication channel is closed.")
            }

            MWFError::Worker_ChannelReservationTimeout { worker_id, timeout_ms } => {
                write!(f, "Timed out after {timeout_ms} ms while waiting to reserve channel capacity for worker '{worker_id}'.")
            }

            MWFError::Worker_AlreadyExists => {
                write!(f, "The requested worker already exists.")
            }

            MWFError::Worker_AlreadyInitialized => {
                write!(f, "The requested worker is already initialized.")
            }

            MWFError::Worker_NotInitialized => {
                write!(f, "The requested worker has not been initialized.")
            }

            MWFError::Worker_Panicked(panic_message) => {
                write!(f, "A worker has panicked: {}", panic_message)
            }

            MWFError::Worker_MessageError(error) => {
                write!(f, "Worker message processing failed: {}", error)
            }

            MWFError::Worker_CannotManageSelf => {
                write!(f, "A worker cannot initialize or close itself.")
            }

            MWFError::Worker_CannotWaitForSelf => {
                write!(f, "A worker cannot wait for itself.")
            }

            MWFError::Worker_AlreadyWaiting { sender_id, waiting_receiver_id, waiting_message_id } => {
                write!(f, "Cannot start send-and-wait. Worker '{sender_id}' is already waiting for worker '{waiting_receiver_id}' to complete message '{waiting_message_id}'.")
            }

            MWFError::Worker_WaitWouldDeadlock { sender_id, waiting_receiver_id, waiting_message_id, wait_chain } => {
                let wait_chain = wait_chain.iter().map(ToString::to_string).collect::<Vec<_>>().join(" -> ");

                write!(f, "Cannot start send-and-wait. Worker '{sender_id}' is already waiting for worker '{waiting_receiver_id}' to complete message '{waiting_message_id}'. This would create a circular wait: {wait_chain}.")
            }

            MWFError::Worker_CurrentContextUnavailable => {
                write!(f, "This operation requires an active MWF worker execution context.")
            }

            MWFError::Worker_DataCountMismatch => {
                write!(f, "The number of data entries must match the number of worker IDs.")
            }

            MWFError::Entity_Invalid { entity_id } => {
                write!(f, "The entity identifier is invalid (EntityID: '{entity_id}').")
            }

            MWFError::ParentWorker_NotFound => {
                write!(f, "The requested father worker was not found.")
            }

            MWFError::Message_Invalid { message_id } => {
                write!(f, "The message identifier is invalid (MessageID: '{message_id}').")
            }

            MWFError::Message_InstanceIDExhausted => {
                write!(f, "MessageInstanceID counter exhausted.")
            }

            MWFError::Message_DataTypeMismatch { expected_type, actual_type } => {
                write!(f, "MessageData type mismatch (expected: '{expected_type}', actual: '{actual_type}').")
            }

            MWFError::Messages_ExceedsChannelCapacity { message_count, channel_capacity } => {
                write!(f, "The message batch contains {message_count} messages, exceeding the worker channel capacity of {channel_capacity}.")
            }

            MWFError::Messages_DataCountMismatch { message_id_count, message_data_count } => {
                write!(f, "The number of message IDs ({message_id_count}) must match the number of message data entries ({message_data_count}).")
            }

            MWFError::MessageWait_RegistryInconsistent => {
                write!(f, "Internal MWF error: a wait cycle was detected, but a worker wait was missing from the registry.")
            }

            MWFError::MessageFlow_InstanceIDExhausted => {
                write!(f, "MessageFlowID counter exhausted.")
            }

            MWFError::MessageFlow_RegistryInconsistent => {
                write!(f, "Internal MWF error: the message flow registry is inconsistent.")
            }

            MWFError::MessageFlow_NotActive => {
                write!(f, "No active message flow is associated with the current worker context.")
            }

            MWFError::MessageFlow_WorkerTaskTerminated { worker_id } => {
                write!(f, "Worker task '{worker_id}' terminated before completing its message flow.")
            }

            MWFError::Error_InstanceIDExhausted => {
                write!(f, "ErrorInstanceID counter exhausted.")
            }

            MWFError::Logging_InstanceIDExhausted => {
                write!(f, "LoggingInstanceID counter exhausted.")
            }

            MWFError::Logging_LogFileInvalidPath => {
                write!(f, "Invalid log file path.")
            }

            MWFError::Logging_LogFileNotConfigured => {
                write!(f, "Log file path is not configured.")
            }

            MWFError::Logging_LogFileAccessFailed(error) => {
                write!(f, "Failed to access log file: {}", error)
            }

            MWFError::BlockingTask_Failed(error) => {
                write!(f, "Blocking task execution failed: {}", error)
            }
        }
    }
}

/// Standard Rust error implementation for FrameworkError.
impl Error for MWFError {}

/// Panic errors of MWF.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
#[allow(non_camel_case_types)]
pub(crate) enum MWFPanic {
    Worker_PriorityChannelClosed,
    Worker_NormalChannelClosed,
    Worker_JoinHandleMissing,
    Worker_CommandBatchInconsistency,

    MWFData_ReadLockPoisoned,
    MWFData_WriteLockPoisoned,

    MWFWrkData_ReadLockPoisoned,
    MWFWrkData_WriteLockPoisoned,
    MWFWrkData_Missing,

    Registry_WorkerMissing,

    MWFErrData_ReadLockPoisoned,
    MWFErrData_WriteLockPoisoned,

    ErrorBuffer_Inconsistency,

    MWFLogData_ReadLockPoisoned,
    MWFLogData_WriteLockPoisoned,

    LogBuffer_Inconsistency,

    MWFMessageWaitData_ReadLockPoisoned,
    MWFMessageWaitData_WriteLockPoisoned,
}

impl MWFPanic {
    pub(crate) fn message(&self) -> &'static str {
        match self {
            MWFPanic::Worker_PriorityChannelClosed => "Internal MWF error: worker priority command channel unexpectedly closed.",

            MWFPanic::Worker_NormalChannelClosed => "Internal MWF error: worker normal command channel unexpectedly closed.",

            MWFPanic::Worker_JoinHandleMissing => "Internal MWF error: JoinHandle unexpectedly missing.",

            MWFPanic::Worker_CommandBatchInconsistency => "Internal MWF error: worker command batch metadata is inconsistent.",

            MWFPanic::MWFData_ReadLockPoisoned => "Internal MWF error: MWF_DATA read lock poisoned.",

            MWFPanic::MWFData_WriteLockPoisoned => "Internal MWF error: MWF_DATA write lock poisoned.",

            MWFPanic::MWFWrkData_ReadLockPoisoned => "Internal MWF error: MWFWrk_DATA read lock poisoned.",

            MWFPanic::MWFWrkData_WriteLockPoisoned => "Internal MWF error: MWFWrk_DATA write lock poisoned.",

            MWFPanic::MWFWrkData_Missing => "Internal MWF error: MWFWrk_DATA is unexpectedly missing",

            MWFPanic::Registry_WorkerMissing => "Internal MWF error: worker unexpectedly missing in registry.",

            MWFPanic::MWFErrData_ReadLockPoisoned => "Internal MWF error: MWFErr_DATA read lock poisoned.",

            MWFPanic::MWFErrData_WriteLockPoisoned => "Internal MWF error: MWFErr_DATA write lock poisoned.",

            MWFPanic::ErrorBuffer_Inconsistency => "Internal MWF error: error buffer is inconsistent.",

            MWFPanic::MWFLogData_ReadLockPoisoned => "Internal MWF error: MWFLog_DATA read lock poisoned.",

            MWFPanic::MWFLogData_WriteLockPoisoned => "Internal MWF error: MWFLog_DATA write lock poisoned.",

            MWFPanic::LogBuffer_Inconsistency => "Internal MWF error: logging buffer is inconsistent.",

            MWFPanic::MWFMessageWaitData_ReadLockPoisoned => "Internal MWF error: MWFMessageWait_DATA read lock poisoned.",

            MWFPanic::MWFMessageWaitData_WriteLockPoisoned => "Internal MWF error: MWFMessageWait_DATA write lock poisoned.",
        }
    }
}
