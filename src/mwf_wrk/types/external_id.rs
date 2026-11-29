use serde::{Deserialize, Serialize};

use crate::string_helper;

/// Unique identifier of an external entity.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Ord, PartialOrd, Serialize, Deserialize)]
pub struct ExternalID(String);

impl ExternalID {
    /// Creates an external entity identifier from a string-like value.
    ///
    /// # Arguments
    ///
    /// * `external_id` - String-like value used as the external entity identifier.
    ///
    /// # Returns
    ///
    /// An [`ExternalID`] containing the supplied value.
    pub fn new(external_id: impl Into<String>) -> Self {
        Self(external_id.into())
    }

    /// Returns the identifier as a string slice.
    ///
    /// # Arguments
    ///
    /// None.
    ///
    /// # Returns
    ///
    /// A string slice containing the identifier.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Returns a shortened version of the identifier that fits within the requested length.
    ///
    /// # Arguments
    ///
    /// * `max_len` - Maximum requested length of the shortened string.
    ///
    /// # Returns
    ///
    /// A shortened string representation of the identifier.
    pub fn to_short_string(&self, max_len: usize) -> String {
        string_helper::to_short_string(self.as_str(), max_len)
    }

    /// Returns whether the identifier is valid.
    ///
    /// Validation rejects empty or whitespace-only identifiers and identifiers containing line
    /// breaks (`\n` or `\r`). Application-specific naming rules are left to the user.
    ///
    /// # Arguments
    ///
    /// None.
    ///
    /// # Returns
    ///
    /// `true` if the identifier is valid; otherwise, `false`.
    pub fn is_valid(&self) -> bool {
        let id = self.0.trim();
        !id.is_empty() && !id.contains('\n') && !id.contains('\r')
    }
}

impl std::fmt::Display for ExternalID {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

impl AsRef<str> for ExternalID {
    fn as_ref(&self) -> &str {
        self.as_str()
    }
}

impl From<&str> for ExternalID {
    fn from(value: &str) -> Self {
        Self(value.to_owned())
    }
}

impl From<String> for ExternalID {
    fn from(value: String) -> Self {
        Self(value)
    }
}

impl From<&ExternalID> for ExternalID {
    fn from(value: &ExternalID) -> Self {
        value.clone()
    }
}
