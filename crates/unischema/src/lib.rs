#![deny(missing_docs)]

//! Unischema describes database tables in Rust, while the program runs.
//!
//! It is meant for libraries and applications whose tables are not known when
//! they are compiled: because plugins add fields, or because the application
//! chooses the names of tables and columns. Everyone adds to one [`Schema`], and
//! conflicts are errors that name both sides.
//!
//! From that description, the `migrate` feature writes migration files for
//! SQLite, PostgreSQL and MySQL, and checks a database when the application
//! starts.
//!
//! # Example
//!
//! ```
//! use unischema::{EntityDef, FieldDef, FieldType, OnDelete, Schema};
//!
//! let user = EntityDef::new("user", "users")
//!     .with_field(FieldDef::new("id", "id", FieldType::Id))?
//!     .with_field(FieldDef::new("email", "email", FieldType::String).with_unique(true))?;
//!
//! let note = EntityDef::new("note", "notes")
//!     .with_field(FieldDef::new("id", "id", FieldType::Id))?
//!     .with_field(
//!         FieldDef::new("authorId", "author_id", FieldType::Id)
//!             .with_references("user", OnDelete::Cascade)
//!             .with_index(true),
//!     )?
//!     .with_field(FieldDef::new("text", "text", FieldType::String))?;
//!
//! let mut schema = Schema::new();
//! schema.register_entities([user, note])?;
//! schema.check()?;
//! # Ok::<(), unischema::SchemaError>(())
//! ```
//!
//! # Main components
//!
//! - [`Schema`] is the registry of all entities. It checks what they reference,
//!   and orders them.
//! - [`EntityDef`] maps a logical name to a table, and has fields and indexes.
//! - [`FieldDef`] maps a logical name to a column. It has a [`FieldType`], and
//!   knows its default, its validation and who may set or see it.
//! - [`Owner`] names who declared something, for errors.
//! - [`Overrides`] let an application rename and hide what a plugin declares.
#![cfg_attr(
    feature = "migrate",
    doc = "- [`migrate`] compares a schema with the last migration, writes files and checks
  databases."
)]
#![cfg_attr(
    feature = "rows",
    doc = "- [`rows`] describes tables by structs, and reads and writes their rows."
)]
#![cfg_attr(
    feature = "http",
    doc = "- [`http`] reads and documents fields that a handler does not know."
)]
//!
//! # Logical names
//!
//! Every entity and field has two names. Code uses the logical one, which never
//! changes. The table or column is only used in SQL, and can be renamed at any
//! time.
//!
//! # Features
//!
//! - `migrate` adds the module of the same name, and needs Uniquery and
//!   Unidatabase.
//! - `rows` adds the module of the same name with `#[derive(Entity)]`, and needs
//!   Uniquery and Unidatabase.
//! - `http` adds the module of the same name, and needs Uniroute and Utoipa.
//!
//! None is enabled by default.

#[cfg(feature = "http")]
pub mod http;
#[cfg(feature = "migrate")]
pub mod migrate;
#[cfg(feature = "rows")]
pub mod rows;
mod schema;
#[cfg(any(feature = "migrate", feature = "rows"))]
mod values;

pub use schema::*;

/// Compiles the examples of the README and the documentation as part of `cargo test`.
#[cfg(all(doctest, feature = "http", feature = "migrate", feature = "rows"))]
#[allow(rustdoc::invalid_codeblock_attributes)] // Docweave shows `title="..."`.
mod doctests {
    macro_rules! pages {
        ($($name:ident $path:literal)+) => {$(
            #[doc = include_str!($path)]
            struct $name;
        )+};
    }

    pages! {
        Readme "../../../README.md"
        QuickStart "../../../docs/getting-started/quick-start.md"
        CheckAtStartup "../../../docs/migrations/check-at-startup.md"
        MoveData "../../../docs/migrations/move-data.md"
        WriteFiles "../../../docs/migrations/write-files.md"
        Errors "../../../docs/requests/errors.md"
        Openapi "../../../docs/requests/openapi.md"
        ReadABody "../../../docs/requests/read-a-body.md"
        Responses "../../../docs/requests/responses.md"
        Encryption "../../../docs/rows/encryption.md"
        OwnTypes "../../../docs/rows/own-types.md"
        Queries "../../../docs/rows/queries.md"
        Transactions "../../../docs/rows/transactions.md"
        Updates "../../../docs/rows/updates.md"
        ByHand "../../../docs/tables/by-hand.md"
        Modules "../../../docs/tables/modules.md"
        Structs "../../../docs/tables/structs.md"
        Values "../../../docs/tables/values.md"
    }
}
