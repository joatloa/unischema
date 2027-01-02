use super::{FieldValue, RowError, RowReader, RowWriter};
use crate::{EntityDef, EntityName, SchemaError};

/// A struct that describes a table, and holds one of its rows.
///
/// Derive it with `#[derive(Entity)]`, which lists the attributes.
pub trait Entity: EntityName + Sized + Send + Sync {
    /// The type of the ID.
    type Id: FieldValue;

    /// The logical names of the columns.
    const FIELDS: &'static [&'static str];

    #[doc(hidden)]
    const ID: &'static str;

    #[doc(hidden)]
    const UPDATED_AT: Option<&'static str>;

    /// Describes the table. [`Schema::register`](crate::Schema::register) adds
    /// it to a schema.
    ///
    /// Columns that the struct does not have can be added to the result.
    ///
    /// # Errors
    ///
    /// Fails if the description is wrong, for example because of a name that
    /// cannot be used.
    fn describe() -> Result<EntityDef, SchemaError>;

    /// The ID of this row.
    fn id(&self) -> &Self::Id;

    #[doc(hidden)]
    fn read(row: &mut RowReader<'_>) -> Result<Self, RowError>;

    #[doc(hidden)]
    fn write(&mut self, row: &mut RowWriter<'_>) -> Result<(), RowError>;
}

/// An [`Entity`] without encrypted fields, which needs no
/// [`Cipher`](super::Cipher). The derive macro implements it.
#[diagnostic::on_unimplemented(
    message = "`{Self}` has encrypted fields, so its table needs a cipher",
    note = "use `Table::with_cipher` instead of `Table::new`"
)]
pub trait Unencrypted: Entity {}
