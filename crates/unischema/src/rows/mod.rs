//! Reads and writes rows as structs.
//!
//! `#[derive(Entity)]` describes a table by a struct, and a [`Table`] runs the
//! queries for it, with the names that the [`Schema`](crate::Schema) has:
//!
//! ```
//! use chrono::{DateTime, Utc};
//! use unischema::{Schema, migrate::create_tables, rows::{Entity, Table}};
//! use uuid::Uuid;
//!
//! #[derive(Entity)]
//! #[entity(table = "notes")]
//! struct Note {
//!     #[field(id)]
//!     id: Uuid,
//!     title: String,
//!     done: bool,
//!     #[field(created_at)]
//!     created_at: DateTime<Utc>,
//! }
//!
//! # #[tokio::main(flavor = "current_thread")]
//! # async fn main() -> Result<(), Box<dyn std::error::Error>> {
//! let mut schema = Schema::new();
//! schema.register::<Note>()?;
//! let notes = Table::<Note>::new(&schema)?;
//! # let options = sqlx::sqlite::SqlitePoolOptions::new().max_connections(1);
//! # let mut pool = options.connect("sqlite::memory:").await?;
//! # create_tables(&pool, &schema).await?;
//!
//! let mut note = Note {
//!     id: Uuid::new_v4(),
//!     title: "Hello".to_owned(),
//!     done: false,
//!     // Set by `insert`.
//!     created_at: DateTime::default(),
//! };
//! notes.insert(&mut pool, &mut note).await?;
//! notes.update(note.id).set(Note::DONE, true).execute(&mut pool).await?;
//!
//! let done = notes.find(&mut pool, Note::DONE.eq(true)).await?;
//! assert_eq!(done[0].title, "Hello");
//! # Ok(())
//! # }
//! ```
//!
//! # Executors
//!
//! Every query runs on whatever [`Driver`](unidatabase::Driver) it gets: a pool,
//! a reference to one (`&mut &pool`), a connection or a transaction.
//! [`transaction`] starts one that accepts errors of your own.
//!
//! # Limits
//!
//! There are no relations, and filters only compare fields with values. For
//! everything else, [`Table::select`] returns a Uniquery `Select` with the right
//! names, and [`Table::fetch`] reads its rows.

mod cipher;
mod entity;
mod error;
mod field;
mod filter;
mod row;
mod table;
mod transaction;
mod value;

pub use cipher::{Cipher, CipherContext};
pub use entity::{Entity, Unencrypted};
pub use error::RowError;
pub use field::{EncryptedField, Field, FieldOf};
pub use filter::Filter;
pub use row::{RowReader, RowWriter};
pub use table::{Table, Update};
pub use transaction::transaction;
pub use value::{FieldValue, Stored, is_text};

pub use unischema_derive::Entity;
