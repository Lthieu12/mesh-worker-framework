//! Worker traits implemented by application-defined worker types.

mod clone_any;
mod worker;

pub(crate) use clone_any::CloneAny;
pub use worker::Worker;
