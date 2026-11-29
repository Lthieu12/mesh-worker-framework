use async_trait::async_trait;

use crate::mwf_wrk::types::{MessageData, WorkerError, WorkerMessage, WorkerTypeID};

/// Interface implemented by all MWF workers.
///
/// Implement this trait to define a worker type, create worker instances, and handle
/// initialization, message processing, and closure.
///
/// MWF creates worker instances by calling `Worker::new()` on the registered worker type.
///
#[async_trait]
pub trait Worker {
    /// Returns the unique identifier of this worker type.
    ///
    /// Every worker implementation must provide a unique WorkerTypeID.
    ///
    /// This associated function is only available on concrete worker
    /// types (`Self: Sized`). It is intentionally excluded from trait
    /// objects (`dyn Worker`) so that MWF can store workers behind
    /// `Box<dyn Worker>`.
    ///
    /// # Arguments
    ///
    /// None.
    ///
    /// # Returns
    ///
    /// The unique identifier assigned to this worker type.
    fn worker_type_id() -> WorkerTypeID
    where
        Self: Sized;

    /// Creates a new worker instance.
    ///
    /// MWF calls this function whenever a new worker
    /// instance must be spawned from its registered
    /// WorkerTypeID.
    ///
    /// The returned instance must be in its initial state.
    /// Runtime resources should be acquired later during
    /// on_init().
    ///
    /// This associated function is only available on concrete worker
    /// types (`Self: Sized`). It is intentionally excluded from trait
    /// objects (`dyn Worker`) so that MWF can store workers behind
    /// `Box<dyn Worker>`.
    ///
    /// # Arguments
    ///
    /// None.
    ///
    /// # Returns
    ///
    /// A new worker instance in its initial state.
    fn new() -> Self
    where
        Self: Sized;

    /// Called once when the worker is initialized.
    ///
    /// If this callback returns an error, the worker enters `InitFailed` and cannot receive
    /// application messages. Use `MWFWrk::abort_worker()` to remove the failed worker.
    ///
    /// # Arguments
    ///
    /// * `init_data` - Application-defined data supplied to `MWFWrk::init_worker()` or a list initialization function.
    ///
    /// # Returns
    ///
    /// `Ok(())` if initialization succeeds, or a `WorkerError` if initialization fails.
    async fn on_init(&mut self, init_data: MessageData) -> Result<(), WorkerError>;

    /// Called whenever the worker receives an application message.
    ///
    /// Messages are processed sequentially. If this callback returns an error, MWF records
    /// the error and continues processing subsequent messages.
    ///
    /// # Arguments
    ///
    /// * `message` - Message received by the worker.
    ///
    /// # Returns
    ///
    /// `Ok(())` if message processing succeeds, or a `WorkerError` if processing fails.
    async fn on_message(&mut self, message: WorkerMessage) -> Result<(), WorkerError>;

    /// Called once when the worker processes its Close command.
    ///
    /// If this callback returns an error, the worker enters `CloseFailed` and remains present
    /// in MWF. Use `MWFWrk::abort_worker()` to remove the failed worker.
    ///
    /// # Arguments
    ///
    /// * `close_data` - Application-defined data supplied to `MWFWrk::close_worker()` or a list closure function.
    ///
    /// # Returns
    ///
    /// `Ok(())` if closure succeeds, or a `WorkerError` if closure fails.
    async fn on_close(&mut self, close_data: MessageData) -> Result<(), WorkerError>;
}
