use super::super::MWFWrk;
use std::time::Duration;

impl MWFWrk {
    /// Suspends the current asynchronous task for the specified duration.
    ///
    /// While the task is suspended, the Tokio runtime can continue executing other tasks,
    /// including MWF workers. This function requires a Tokio runtime with its time driver enabled.
    ///
    /// # Arguments
    ///
    /// * `duration` - Amount of time for which the current task is suspended.
    ///
    /// # Returns
    ///
    /// Nothing. The function returns after the specified duration has elapsed.
    pub async fn sleep(duration: Duration) {
        tokio::time::sleep(duration).await;
    }
}
