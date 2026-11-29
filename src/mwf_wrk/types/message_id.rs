use serde::{Deserialize, Serialize};

use crate::string_helper;

/// Identifies the functional purpose of a message
/// (e.g. "Start", "Stop", "AcquisitionDone").
#[derive(Debug, Clone, PartialEq, Eq, Hash, Ord, PartialOrd, Serialize, Deserialize)]
pub struct MessageID(String);

impl MessageID {
    /// Creates a message identifier from a string-like value.
    ///
    /// # Arguments
    ///
    /// * `message_id` - Identifier describing the message purpose.
    ///
    /// # Returns
    ///
    /// A [`MessageID`] containing the supplied value.
    pub fn new(message_id: impl Into<String>) -> Self {
        Self(message_id.into())
    }

    /// Returns the identifier as a string slice.
    ///
    /// # Arguments
    ///
    /// None.
    ///
    /// # Returns
    ///
    /// A string slice containing the message identifier.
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
    /// A shortened string representation of the message identifier.
    pub fn to_short_string(&self, max_len: usize) -> String {
        string_helper::to_short_string(self.as_str(), max_len)
    }

    /// Returns whether the message identifier is valid.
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

impl std::fmt::Display for MessageID {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

impl AsRef<str> for MessageID {
    fn as_ref(&self) -> &str {
        self.as_str()
    }
}

impl From<&str> for MessageID {
    fn from(value: &str) -> Self {
        Self(value.to_owned())
    }
}

impl From<String> for MessageID {
    fn from(value: String) -> Self {
        Self(value)
    }
}

impl From<&MessageID> for MessageID {
    fn from(value: &MessageID) -> Self {
        value.clone()
    }
}
