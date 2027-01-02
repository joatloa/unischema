use std::path::PathBuf;

use thiserror::Error;

use crate::SchemaError;

/// Why migrations could not be written, or the database does not fit.
#[derive(Debug, Error)]
#[non_exhaustive]
pub enum MigrateError {
    /// The schema itself is wrong.
    #[error(transparent)]
    Schema(#[from] SchemaError),

    /// Some changes have to be made by hand.
    #[error("some changes have to be made by hand:\n- {}", .0.join("\n- "))]
    Refused(
        /// What changed, why it is refused and what to do.
        Vec<String>,
    ),

    /// The schema changed, but the migration files were not written.
    #[error(
        "the migration files are out of date. Write them by syncing on your own computer, where \
         `CI` is not set, and commit them:\n- {}",
        .0.join("\n- ")
    )]
    OutOfDate(
        /// The missing changes.
        Vec<String>,
    ),

    /// The tables in the database are not those of the schema.
    #[error(
        "the database does not match the schema. Write the migration files with \
         `Migrations::sync`, and run them:\n- {}",
        .0.join("\n- ")
    )]
    Mismatch(
        /// What is missing or different.
        Vec<String>,
    ),

    /// The template of a data step is wrong.
    #[error("invalid template: {0}")]
    Template(String),

    /// The snapshot cannot be used.
    #[error("the snapshot cannot be used: {0}")]
    Snapshot(String),

    /// The name for the files has characters that it cannot have.
    #[error("'{0}' is not a name for migration files: use letters, digits, '_' and '-'")]
    InvalidName(String),

    /// A file or directory could not be read or written.
    #[error("cannot access '{}': {source}", .path.display())]
    #[non_exhaustive]
    File {
        /// The file or directory.
        path: PathBuf,
        /// What went wrong.
        source: std::io::Error,
    },

    /// A change cannot be written as SQL.
    #[error("cannot write SQL: {0}")]
    Sql(String),

    /// Only SQLite, PostgreSQL and MySQL are supported.
    #[error("only SQLite, PostgreSQL and MySQL are supported")]
    UnsupportedDialect,

    /// The database failed.
    #[error("database operation failed: {0}")]
    Database(#[source] Box<dyn std::error::Error + Send + Sync>),
}
