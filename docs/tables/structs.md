---
title: Tables as structs
description: Describe a table and its rows with one struct.
icon: table
---

With the feature `rows`, a struct is the shortest way to describe a table:

```rust
use chrono::{DateTime, Utc};
use unischema::{Schema, SchemaError, rows::Entity};
use uuid::Uuid;

#[derive(Entity)]
#[entity(table = "notes", unique(author_id, slug))]
struct Note {
    #[field(id)]
    id: Uuid,

    #[field(references = "user", on_delete = "cascade", index)]
    author_id: Uuid,

    #[field(max_length = 80)]
    slug: String,

    // Optional, because it is an `Option`.
    text: Option<String>,

    #[field(created_at)]
    created_at: DateTime<Utc>,
}

fn register(schema: &mut Schema) -> Result<(), SchemaError> {
    schema.register::<Note>()
}
```

- Every field is a column with the same name. It is required, unless its type is an `Option`.
- One field has to be the `id`.
- Times marked `created_at` or `updated_at` are set for you.

[Attributes](../reference/attributes.md) lists all of them, and [field types](../reference/field-types.md) which Rust types you can use.

## Point to another table

`references` holds the ID of another entity. What happens if that row is deleted?

| `on_delete` | Effect |
|---|---|
| `"restrict"` (default) | It can't be deleted while something refers to it |
| `"cascade"` | This row is deleted too |
| `"set_null"` | The field becomes empty |

A table can refer to itself. Two tables can't refer to each other, because neither could be created first.

## Keep the fields of others

If plugins may add fields to your table, leave room for their values:

```rust
use unischema::{AdditionalFields, rows::Entity};

#[derive(Entity)]
struct User {
    #[field(id)]
    id: String,
    name: String,
    #[field(additional)]
    additional_fields: AdditionalFields,
}
```

[Modules and plugins](./modules.md) shows the other side.
