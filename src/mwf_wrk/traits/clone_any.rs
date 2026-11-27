use std::any::Any;

/// Trait allowing dynamically typed values to be cloned.
pub(crate) trait CloneAny: Send + Sync {
    /// Returns the stored value as Any for type inspection.
    fn as_any(&self) -> &dyn Any;

    /// Clones the stored value while preserving its concrete type.
    fn clone_box(&self) -> Box<dyn CloneAny>;

    /// Converts the boxed value back to Any for downcasting.
    fn into_any(self: Box<Self>) -> Box<dyn Any + Send + Sync>;
}

impl<T> CloneAny for T
where
    T: Any + Clone + Send + Sync,
{
    fn as_any(&self) -> &dyn Any {
        self
    }

    fn clone_box(&self) -> Box<dyn CloneAny> {
        Box::new(self.clone())
    }

    fn into_any(self: Box<Self>) -> Box<dyn Any + Send + Sync> {
        self
    }
}
