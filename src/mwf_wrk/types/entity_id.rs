use serde::{Deserialize, Serialize};

use crate::mwf_wrk::types::{ExternalID, WorkerID};

/// Identifier of an entity interacting with MWF.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum EntityID {
    /// MWF worker entity.
    Worker(WorkerID),
    /// External entity not managed by MWF.
    External(ExternalID),
}

impl std::fmt::Display for EntityID {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            EntityID::Worker(worker_id) => {
                write!(f, "{worker_id}")
            }

            EntityID::External(external_id) => {
                write!(f, "External:{external_id}")
            }
        }
    }
}

impl EntityID {
    /// Creates an entity identifier for an MWF worker.
    ///
    /// # Arguments
    ///
    /// * `worker_id` - Worker identifier to wrap in an entity identifier.
    ///
    /// # Returns
    ///
    /// An [`EntityID`] representing the supplied worker.
    pub fn new_worker(worker_id: WorkerID) -> Self {
        Self::Worker(worker_id)
    }

    /// Creates an entity identifier for an external entity.
    ///
    /// # Arguments
    ///
    /// * `external_id` - String-like value used as the external entity identifier.
    ///
    /// # Returns
    ///
    /// An [`EntityID`] representing the supplied external entity.
    pub fn new_external(external_id: impl Into<ExternalID>) -> Self {
        Self::External(external_id.into())
    }

    /// Returns whether this entity identifier is valid.
    ///
    /// Worker entity identifiers are accepted. External entity identifiers must contain at least
    /// one non-whitespace character and must not contain line breaks.
    ///
    /// # Arguments
    ///
    /// None.
    ///
    /// # Returns
    ///
    /// `true` if this entity identifier is valid; otherwise, `false`.
    pub fn is_valid(&self) -> bool {
        match self {
            Self::Worker(_) => true,
            Self::External(external_id) => external_id.is_valid(),
        }
    }

    /// Returns a shortened human-readable representation of this entity identifier.
    ///
    /// Worker identifiers preserve their generated worker counter whenever possible. External
    /// identifiers are truncated at the end.
    ///
    /// # Arguments
    ///
    /// * `max_len` - Maximum requested length of the shortened string.
    ///
    /// # Returns
    ///
    /// A shortened string representation of this entity identifier.
    pub fn to_short_string(&self, max_len: usize) -> String {
        match self {
            EntityID::Worker(worker_id) => worker_id.to_short_string(max_len),
            EntityID::External(external_id) => external_id.to_short_string(max_len),
        }
    }
}
