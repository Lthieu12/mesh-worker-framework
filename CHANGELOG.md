# Changelog

All notable changes to this project will be documented in this file.

The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/).

## [Unreleased]

## [0.16.0] - 2026-11-29

### Added

- **Per-worker configuration**
  - Added `WorkerDefaultConfig` to define the default channel capacities and channel reservation timeout applied to newly spawned workers.
  - Added `WorkerConfig` to customize normal channel capacity, priority channel capacity and channel reservation timeout for individual workers.
  - Added `MWFWrk::spawn_worker_with_config()` to spawn workers with a custom configuration.
  - Added `MWFWrk::get_worker_config()` to retrieve the configuration associated with a worker.
  - Extended `WorkerStatus` with `channel_reservation_timeout_ms` to expose each worker's configured reservation timeout.

- **Channel reservation timeouts**
  - Added `channel_reservation_timeout_ms` to configure the maximum time spent waiting for sufficient channel capacity.
  - Applied reservation timeouts to normal and priority message sending, including batch message sending, and worker closure requests.
  - Added `MWFError::Worker_ChannelReservationTimeout` when channel capacity cannot be reserved within the configured timeout.
  - Added `MWFError::Worker_InvalidConfiguration` for invalid worker-specific configurations.

### Changed

- **Worker configuration**
  - Grouped default worker channel capacities and reservation timeout into `WorkerDefaultConfig`, accessible through `MWFConfig::worker_default_config`.
  - Workers spawned with `MWFWrk::spawn_worker()` inherit the framework's default worker configuration.
  - Workers spawned with `MWFWrk::spawn_worker_with_config()` use their individually supplied configuration.
  - `MWFWrk::get_worker_status()` now reports the actual channel capacities and reservation timeout configured for each worker.

- **Worker closure**
  - `MWFWrk::close_worker()` now restores the worker to the `Initialized` state if channel reservation times out, the channel is closed before admission, or the operation is cancelled before the Close command is queued.
  - Close commands remain ordered after all commands already admitted to the normal and priority channels.

- **Send-and-wait timeout semantics**
  - Changed the behavior of `timeout_ms` in `send_message_and_wait()` and `send_priority_message_and_wait()`.
  - The timeout now starts after successful message admission and limits only the wait for the requested completion.
  - Channel admission is independently limited by the receiving worker's `channel_reservation_timeout_ms`.
  - Setting `timeout_ms` to `None` disables the completion timeout but does not disable the channel reservation timeout.
  - A completion timeout does not cancel a message that has already been admitted. The worker continues processing it, and an active MessageFlow remains active until explicitly completed or the WorkerTask terminates.

#### Breaking API changes

- Renamed `MWFConfiguration` to `MWFConfig`.
- Renamed `MWF::init_with_configuration()` to `MWF::init_with_config()`.
- Renamed `MWF::get_configuration()` to `MWF::get_config()`.
- Moved `worker_normal_channel_capacity` and `worker_priority_channel_capacity` from `MWFConfig` into the nested `worker_default_config` field, using `normal_channel_capacity` and `priority_channel_capacity`.
- Added `channel_reservation_timeout_ms` to the public `WorkerStatus` structure. Applications constructing `WorkerStatus` directly or destructuring all its fields must account for this new field.

  Example configuration:

  ```rust
  let config = MWFConfig {
      worker_default_config: WorkerDefaultConfig {
          normal_channel_capacity: 100,
          ..Default::default()
      },
      ..Default::default()
  };
  ```

#### Runtime behavior and compatibility

- Channel capacity reservations are now bounded by the receiving worker's configured `channel_reservation_timeout_ms`. The default is 1,000 milliseconds.
- Applications that previously relied on message sending waiting indefinitely for channel capacity may need to increase this timeout or handle `MWFError::Worker_ChannelReservationTimeout`.
- The reservation timeout does not limit the execution time of worker callbacks.
- Applications that relied on `timeout_ms` to limit the entire send-and-wait operation must account for the new behavior. Use an outer `tokio::time::timeout()` when a total operation deadline is required.

### Tests

- Added tests for default and custom worker configurations.
- Added tests for invalid worker configurations.
- Added tests for normal and priority channel reservation timeouts, including batch message sending.
- Added tests for worker closure reservation timeouts and cancellation, verifying that the worker state is restored correctly.

## [0.15.0] - 2026-11-27

### Added

- **Batch message sending**
  - Added `MWFWrk::send_messages()` to send multiple messages to a worker in a single operation.
  - Added `MWFWrk::send_priority_messages()` to send multiple priority messages to a worker in a single operation.
  - Each message has its own `MessageID` and `MessageData`.
  - Message data can contain different Rust types within the same batch.
  - Batch admission is atomic: either all messages are admitted to the worker channel or none are.
  - Batch sending waits asynchronously until sufficient channel capacity is available.
  - Batches exceeding the maximum channel capacity are rejected immediately.
  - A worker closing while a batch is waiting for capacity causes the batch admission to fail without admitting any messages.

- **MessageData cloning**
  - Implemented `Clone` for `MessageData`.
  - Cloning dynamically invokes the `Clone` implementation of the contained concrete type.
  - Supports shared payloads such as `Arc<T>` without deep-copying the underlying data.

- **New error variants**
  - Added `Messages_DataCountMismatch` when message IDs and message data collections have different lengths.
  - Added `Messages_ExceedsChannelCapacity` when a batch exceeds the configured maximum worker channel capacity.

### Changed

- **Batch message scheduling**
  - Normal batches preserve their original message order and follow FIFO scheduling.
  - Priority batches preserve their original message order while retaining the existing LIFO scheduling policy between priority submissions.
  - Priority messages continue to be processed before normal messages.
  - Each message is still processed individually by the worker task. A callback failure does not prevent subsequent messages in an admitted batch from being processed.

- **WorkerStatus**
  - Clarified that `normal_channel_size` and `priority_channel_size` include queued commands and outstanding channel capacity reservations.
  - Clarified that `normal_channel_capacity` and `priority_channel_capacity` represent the maximum number of commands that can be queued in each channel.

#### Breaking API changes

- Marked the following public enums as `#[non_exhaustive]`:
  - `MWFError`
  - `WorkerState`
  - `LogAction`
  - `LogStatus`
  - `WorkerOutputFormat`
  - `LogOutputFormat`
  - `ErrorOutputFormat`

  Downstream crates must include a wildcard (`_`) arm when matching on these enums.
  This allows new variants to be introduced in future releases without requiring
  downstream crates to update their exhaustive matches.

- Marked `dev_support::simulation_worker::SimulationBehavior` as `#[non_exhaustive]`.

### Tests

- Added integration tests for normal and priority batch message sending.
- Added tests for heterogeneous message data, including shared `Arc<T>` payloads.
- Added tests for concurrent individual and batch message submissions.
- Added tests for FIFO/LIFO ordering and interleaved batches and individual messages.
- Added tests for atomic batch admission, insufficient channel capacity and worker shutdown during pending admission.
- Added tests for batch-send cancellation, verifying that reserved channel capacity is released.
- Added tests for invalid message IDs, mismatched collection sizes and empty batches.
- Added tests verifying that callback failures do not cancel subsequent batch messages.
- Added an integration test verifying that a queued message cannot complete an already completed MessageFlow.
- Added configuration validation tests covering invalid channel capacities, buffer capacities and log file size limits.

## [0.14.0] - 2026-11-17

### Added

- Add MWFWrk::init_children() to request sequential initialization of all child workers of an entity, with individual initialization data for each worker.
- Add MWFWrk::close_children() to request sequential closure of all child workers of an entity, with individual closing data for each worker.

## [0.13.0] - 2026-11-12

### Added

- Added MWFWrk::init_worker_list() to request initialization of multiple workers using individual initialization data.
- Added MWFWrk::close_worker_list() to request closure of multiple workers using individual closing data.

## [0.12.0] - 2026-11-11

### Added

- Add `MWFLog::get_log_file_status()` to retrieve the current file logging status and configured file path.
- Add `get_short_string()` to `EntityID` and `ExternalID` to retrieve shortened string representations.

## [0.11.0] - 2026-11-11

### Added

- Add MWF::get_configuration() to retrieve a copy of the configuration used to initialize MWF.
- Add the crate license to MWFInfo returned by MWF::get_info().
- Include the complete getting_started example in the Rust documentation of MWF::init(), directly sourcing the example files.

### Changed

#### Breaking API changes

Add the license field to the public MWFInfo structure. This may require code changes for applications that construct MWFInfo directly or destructure all its fields. Applications using MWF::get_info() without constructing MWFInfo remain unaffected.

## [0.10.0] - 2026-11-04

### Added

#### MessageFlow and messaging

- Add `MessageWaitMode` with `WaitThisMessage` and `WaitThisMessageFlow`.
- Add `MWFWrk::message_flow_end()` to explicitly complete a MessageFlow.
- Propagate MessageFlow context across chained messages sent to the same worker.
- Track pending waits to prevent self-waits, concurrent waits from the same worker, and circular wait deadlocks.
- Include detected wait chains in deadlock errors.
- Clean up active MessageFlows when a `WorkerTask` terminates.

#### Worker lifecycle and execution context

- Add task-local worker execution context.
- Add `MWFWrk::get_current_worker_id()` and `MWFWrk::get_current_parent_id()`.
- Reject attempts by a worker to initialize, close, or wait for itself.
- Reject MWF initialization and shutdown calls from worker execution contexts.
- Validate worker execution contexts before accepting framework API operations.

#### Worker management and API improvements

- Validate `WorkerTypeID`, `ExternalID`, `MessageID`, and `EntityID` values.
- Add public identifier validation methods.
- Derive `Serialize` and `Deserialize` for `EntityID`.
- Add explicit `MWFError` variants for invalid execution contexts, self-management, self-waits, and deadlock detection.

#### Examples, tests, and documentation

- Add a MessageFlow example with logging.
- Update existing examples and simulation workers.
- Expand tests for MessageFlow completion, timeout handling, worker context, deadlock prevention, lifecycle management, panic cleanup, and logging failures.
- Improve the README and architecture documentation.
- Update Windows and Linux verification scripts.
- Add MIT license information and package documentation metadata.

### Changed

#### Breaking API changes

- `Worker::on_init()` now receives only `MessageData`. Use `MWFWrk::get_current_worker_id()` and `MWFWrk::get_current_parent_id()` to retrieve the current worker context.
- `MWFWrk::send_message_and_wait()` and `MWFWrk::send_priority_message_and_wait()` now require a `MessageWaitMode` argument.
- `MWFLog::wait_log()` now returns `Result<Option<LogList>, MWFError>`.
- `MWFErr::wait_error()` now returns `Result<Option<ErrorList>, MWFError>`.
- Worker list APIs now accept `&[WorkerID]` instead of `&Vec<WorkerID>`.
- New `MWFError` variants may require updates to exhaustive match expressions.

#### Runtime behavior and compatibility

- Extend send-and-wait timeouts to cover both channel admission and message completion.
- Keep messages accepted by a receiver and active MessageFlows running when the caller times out.
- Allow newly received priority messages to be processed before pending normal messages.
- Ignore duplicate `WorkerID` values in worker list operations, processing each unique worker only once.
- Make `abort_worker_list()` a best-effort operation: continue processing the remaining workers after an error and return the first encountered error after processing the list.
- Include the MWF instance ID in generated `WorkerID` values to prevent collisions across successive initialization cycles. The format is now `WorkerTypeID:MWFInstanceID:WorkerCounter`.
- Bind pending log and error waits to the MWF instance in which they were started.
- Return `Ok(None)` when pending log or error waits are released by framework shutdown.
- Set Rust 1.85 as the minimum supported version.
- Restrict enabled Tokio features to those required by MWF.

### Fixed

- Prevent logging failures from interrupting worker execution or spawning.
- Preserve in-memory log events when file writing fails.
- Automatically disable file logging when a write fails or the configured maximum file size is reached.
- Prevent file logging from being re-enabled after its file handle has been closed.
- Improve worker task cleanup and panic handling.
- Preserve late log and error events from aborted workers for diagnostics, retaining their original `WorkerID` values.

### Removed

- Remove the unused `bincode` dependency.

This release includes a small number of breaking API changes. The required updates should generally be straightforward: adjust worker initialization and send-and-wait calls, and account for new MWFError variants in exhaustive matches where applicable.
