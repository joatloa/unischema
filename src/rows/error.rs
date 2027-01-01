use std::error::Error;

use thiserror::Error as ThisError;
use unidatabase::{ConstraintKind, DatabaseError};

use crate::{
    EntityDef, FieldError, SchemaError,
    schema::{index_name, shorten},
};

/// Why a row could not be read or written.
///
/// Every error of a driver converts into it, so it can be the error of a
/// transaction.
#[derive(Debug, ThisError)]
#[non_exhaustive]
pub enum RowError {
    /// The schema does not have the entity, or one of its fields.
    #[error(transparent)]
    Schema(#[from] SchemaError),

    /// An additional field was rejected.
    #[error(transparent)]
    Field(#[from] FieldError),

    /// Another row has the same value in a unique field.
    #[error("another row has the same value{}", .field.as_ref().map(|field| format!(" in field '{field}'")).unwrap_or_default())]
    #[non_exhaustive]
    Conflict {
        /// The logical name of the field. `None` if the index covers several
        /// fields, or is not named after its table and column, which happens
        /// after one of them was renamed.
        field: Option<String>,

        /// What the database calls the index, or its columns.
        constraint: Option<String>,
    },

    /// A reference points to a row that does not exist, or a row is still
    /// referenced.
    #[error("the operation violates a reference between rows")]
    Reference,

    /// A stored value does not have the type of its field.
    #[error("column '{column}' has an unexpected value: {reason}")]
    #[non_exhaustive]
    Decode {
        /// The column.
        column: String,
        /// What is wrong with the value.
        reason: String,
    },

    /// A value could not be encrypted or decrypted.
    #[error("field '{field}' could not be encrypted or decrypted: {source}")]
    #[non_exhaustive]
    Cipher {
        /// The logical name of the field.
        field: String,
        /// The error of the cipher.
        source: Box<dyn Error + Send + Sync>,
    },

    /// The database failed.
    #[error("database operation failed: {0}")]
    Database(#[source] Box<dyn Error + Send + Sync>),
}

impl<D: DatabaseError> From<D> for RowError {
    fn from(error: D) -> Self {
        match error.constraint() {
            Some(ConstraintKind::Unique) => Self::Conflict {
                field: None,
                constraint: violated_constraint(&error.to_string()),
            },
            Some(ConstraintKind::ForeignKey) => Self::Reference,
            _ => Self::Database(Box::new(error)),
        }
    }
}

impl RowError {
    /// Completes a conflict with the field, if the index covers only one.
    pub(super) fn name_field(self, entity: &EntityDef) -> Self {
        let Self::Conflict {
            field: None,
            constraint: Some(constraint),
        } = self
        else {
            return self;
        };

        // SQLite and MySQL put the table in front.
        let table = entity.table_name();
        let name = constraint
            .strip_prefix(&format!("{table}."))
            .unwrap_or(&constraint);
        let field = entity.fields().iter().find(|field| {
            let column = field.column_name();
            name == column || name == shorten(index_name(table, &[column]))
        });

        Self::Conflict {
            field: field.map(|field| field.logical_name().to_owned()),
            constraint: Some(constraint),
        }
    }
}

/// Finds the constraint in the message of a uniqueness error, since the drivers
/// have no common way to ask for it:
///
/// | Database | Message |
/// | --- | --- |
/// | SQLite | `UNIQUE constraint failed: users.email` |
/// | PostgreSQL | `duplicate key value violates unique constraint "idx_users_email"` |
/// | MySQL | `Duplicate entry 'a@example.com' for key 'users.idx_users_email'` |
///
/// MySQL's message also contains the value, which a client may have chosen. The
/// key comes after it, so the last match counts.
fn violated_constraint(message: &str) -> Option<String> {
    let (_, name) = message
        .rsplit_once("for key '")
        .or_else(|| message.rsplit_once("unique constraint \""))
        .or_else(|| message.rsplit_once("constraint failed: "))?;
    let name = name.split(['\'', '"']).next()?.trim();

    (!name.is_empty()).then(|| name.to_owned())
}
