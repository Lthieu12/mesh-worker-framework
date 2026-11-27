/// Log execution status.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum LogStatus {
    Start,
    Ok,
    Error,
}
