use crate::MWFError;
use crate::mwf_wrk::traits::CloneAny;

/// Type-erased container for application-defined message data.
///
/// `MessageData` can store any Rust type implementing
/// `Clone + Send + Sync + 'static`.
///
/// The concrete type is erased while stored, allowing messages containing
/// different data types to be transported through the same MWF interfaces.
///
/// The stored value can be checked using [`is()`](Self::is), inspected using
/// [`type_name()`](Self::type_name), and recovered using [`into()`](Self::into).
///
/// `MessageData` implements `Clone`. Cloning it invokes the `Clone`
/// implementation of the stored concrete type. This does not necessarily
/// perform a deep copy of the underlying data. For example, cloning a
/// `MessageData` containing an `Arc<T>` only clones the `Arc`, allowing
/// multiple messages to share the same payload.
pub struct MessageData {
    /// Stored message data with its concrete type erased.
    value: Box<dyn CloneAny>,

    /// Fully qualified Rust type name of the stored message data.
    type_name: &'static str,
}

impl MessageData {
    /// Creates a new `MessageData` by cloning the provided value.
    ///
    /// The stored value can later be recovered with `into()`. If the value is an `Arc<T>`, only
    /// the `Arc` handle is cloned, allowing the underlying data to be shared.
    ///
    /// # Arguments
    ///
    /// * `value` - Value to clone and store in `MessageData`.
    ///
    /// # Returns
    ///
    /// A `MessageData` containing a clone of the supplied value.
    pub fn new<T>(value: &T) -> Self
    where
        T: Clone + Send + Sync + 'static,
    {
        Self { value: Box::new(value.clone()), type_name: std::any::type_name::<T>() }
    }

    /// Returns whether the stored value has exactly the requested concrete type `T`.
    ///
    /// # Arguments
    ///
    /// None.
    ///
    /// # Returns
    ///
    /// `true` if the stored value has exactly type `T`; otherwise, `false`.
    pub fn is<T>(&self) -> bool
    where
        T: Send + Sync + 'static,
    {
        self.value.as_any().is::<T>()
    }

    /// Returns the fully qualified Rust type name of the stored value.
    ///
    /// # Arguments
    ///
    /// None.
    ///
    /// # Returns
    ///
    /// The fully qualified Rust type name of the stored value.
    pub fn type_name(&self) -> &'static str {
        self.type_name
    }

    /// Consumes this `MessageData` and returns the stored value as type `T`.
    ///
    /// If the stored value has a different concrete type, `MWFError::Message_DataTypeMismatch`
    /// is returned.
    ///
    /// # Arguments
    ///
    /// None.
    ///
    /// # Returns
    ///
    /// The stored value as type `T`, or `MWFError::Message_DataTypeMismatch` if the concrete type differs.
    pub fn into<T>(self) -> Result<T, MWFError>
    where
        T: Send + Sync + 'static,
    {
        // Retrieve the expected type name.
        let expected_type = std::any::type_name::<T>();

        // Separate the stored value from its type name before consuming it.
        let Self { value, type_name } = self;

        // Downcast the stored value to the requested type.
        let value = value.into_any().downcast::<T>().map_err(|_| MWFError::Message_DataTypeMismatch { expected_type, actual_type: type_name })?;

        Ok(*value)
    }
}

impl Clone for MessageData {
    fn clone(&self) -> Self {
        Self { value: self.value.clone_box(), type_name: self.type_name }
    }
}

impl std::fmt::Debug for MessageData {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("MessageData").field("type_name", &self.type_name).finish()
    }
}
