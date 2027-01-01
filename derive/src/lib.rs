//! `#[derive(Entity)]` for Unischema. Use it through Unischema's `rows` feature.

#![deny(missing_docs)]

mod attributes;
mod expand;

use proc_macro::TokenStream;
use syn::{DeriveInput, parse_macro_input};

/// Implements `unischema::rows::Entity` for a struct with named fields.
///
/// It also adds a constant for each column, such as `Note::AUTHOR_ID`, which
/// filters and updates use.
///
/// # The struct
///
/// ```text
/// #[entity(name = "note", table = "notes", index(author_id, slug), unique(slug))]
/// ```
///
/// - `name` is the logical name. The default is the name of the struct in lower
///   camel case.
/// - `table` is the table. The default is the logical name.
/// - `index(...)` and `unique(...)` are indexes over several fields, and can be
///   repeated.
///
/// # Its fields
///
/// Every field is a column with the name of the field. A type of `Option` makes
/// it optional. The attribute `#[field(...)]` accepts:
///
/// - `id`: the primary key. Exactly one field needs it.
/// - `column = "..."`: another column name.
/// - `references = "entity"`: the ID of another entity. `on_delete` is
///   `"cascade"`, `"set_null"` or `"restrict"`, which is the default.
/// - `unique`, `index`: an index over this field.
/// - `max_length = 100`: the length of a string.
/// - `encrypted`: a string that is encrypted with a `Cipher`.
/// - `created_at`, `updated_at`: a `DateTime<Utc>` that is set on its own.
/// - `additional`: not a column, but the `AdditionalFields` that others declare.
/// - `skip`: not stored. It gets its `Default` when a row is read.
#[proc_macro_derive(Entity, attributes(entity, field))]
pub fn entity(input: TokenStream) -> TokenStream {
    expand::expand(&parse_macro_input!(input as DeriveInput))
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}
