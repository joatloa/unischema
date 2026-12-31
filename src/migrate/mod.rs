//! Writes migration files, and checks that a database matches the schema.
//!
//! Nothing here changes the tables of a running application. The parts work
//! together like this:
//!
//! 1. A test calls [`Migrations::sync`]. It compares the [`Schema`](crate::Schema)
//!    with a [`Snapshot`], which describes the tables after the last migration,
//!    and writes files for the differences.
//! 2. You review the files, and run them with `sqlx migrate` or
//!    `diesel migration`.
//! 3. The application calls [`check()`] when it starts. It fails if a file was
//!    not run.
//!
//! [`create_tables`] is a shortcut for tests and examples, which need no files.
//!
//! # Comparing
//!
//! [`compare()`] is what [`Migrations::sync`] uses, without files. It returns a
//! [`Comparison`], whose [`Change`]s become a [`Script`].
//!
//! # What the database enforces
//!
//! - Tables get a primary key, foreign keys and indexes.
//! - `NOT NULL` is only part of new tables. A column that is added later accepts
//!   `NULL`, because SQLite cannot add another one to a table with rows.
//! - Columns have no defaults. Rows are written by code that knows the schema,
//!   and sets them.

mod change;
mod check;
mod compare;
mod error;
mod files;
mod inspect;
mod names;
mod snapshot;
mod sql;
mod template;

pub use change::Change;
pub use check::{check, create_tables};
pub use compare::{Comparison, compare};
pub use error::MigrateError;
pub use files::{Migrations, Synced};
pub use snapshot::Snapshot;
pub use sql::Script;
pub use template::render_template;

/// The database that SQL is written for.
pub use unidatabase::Dialect;
