/// Output format used to represent worker information.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum WorkerOutputFormat {
    /// Human-readable terminal output.
    Terminal,
    /// Comma-separated values output.
    CSV,
}
