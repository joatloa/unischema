use std::fmt;

/// Who declared an entity or a field.
///
/// An owner is only a name, such as `the application` or `plugin 'billing'`.
/// Errors about conflicts show it, so that a clash names both sides.
///
/// [`Schema::set_registrant`](super::Schema::set_registrant) assigns one to
/// everything that is registered afterwards.
///
/// # Examples
///
/// ```
/// use unischema::Owner;
///
/// assert_eq!(Owner::new("plugin 'billing'").to_string(), "plugin 'billing'");
/// assert_eq!(Owner::default().to_string(), "an unnamed owner");
/// ```
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Owner(Option<String>);

impl Owner {
    /// Creates an owner with the name that errors show.
    pub fn new(name: impl Into<String>) -> Self {
        Self(Some(name.into()))
    }

    /// Returns the name, or `None` if nobody was named.
    pub fn name(&self) -> Option<&str> {
        self.0.as_deref()
    }

    /// Becomes `owner`, unless somebody was named before.
    pub(super) fn assign(&mut self, owner: &Self) {
        if self.0.is_none() {
            self.clone_from(owner);
        }
    }
}

impl From<&str> for Owner {
    fn from(name: &str) -> Self {
        Self::new(name)
    }
}

impl From<String> for Owner {
    fn from(name: String) -> Self {
        Self::new(name)
    }
}

impl fmt::Display for Owner {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.name().unwrap_or("an unnamed owner"))
    }
}
