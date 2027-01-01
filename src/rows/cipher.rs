use std::error::Error;

/// Encrypts the fields that are declared as `#[field(encrypted)]`.
///
/// Unischema has no implementation, because it does not manage keys.
///
/// The [`CipherContext`] says where a value belongs. Authenticate it together
/// with the value, so that an encrypted value cannot be moved to another row or
/// field.
pub trait Cipher: Send + Sync + 'static {
    /// Encrypts a value, and returns text.
    ///
    /// # Errors
    ///
    /// Fails if the value cannot be encrypted.
    fn encrypt(
        &self,
        value: &str,
        context: &CipherContext<'_>,
    ) -> Result<String, Box<dyn Error + Send + Sync>>;

    /// Decrypts what [`encrypt`](Self::encrypt) returned.
    ///
    /// # Errors
    ///
    /// Fails if the text was changed, or belongs to another context.
    fn decrypt(
        &self,
        encrypted: &str,
        context: &CipherContext<'_>,
    ) -> Result<String, Box<dyn Error + Send + Sync>>;
}

/// Where an encrypted value belongs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct CipherContext<'a> {
    /// The logical name of the entity.
    pub entity: &'a str,
    /// The logical name of the field.
    pub field: &'a str,
    /// The ID of the row, as text.
    pub row_id: &'a str,
}
