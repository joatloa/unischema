---
title: Describe tables by hand
label: By hand
description: Build a description without a struct.
icon: pencil
---

You don't need a struct to describe a table. This is useful without the feature `rows`, or if even the fields depend on settings:

```rust
use unischema::{EntityDef, FieldDef, FieldType, OnDelete, SchemaError};

fn note() -> Result<EntityDef, SchemaError> {
    EntityDef::new("note", "notes")
        .with_field(FieldDef::new("id", "id", FieldType::Id))?
        .with_field(
            FieldDef::new("authorId", "author_id", FieldType::Id)
                .with_references("user", OnDelete::Cascade)
                .with_index(true),
        )?
        .with_field(FieldDef::new("slug", "slug", FieldType::String).with_max_length(80))?
        // Each author can use a slug once.
        .with_unique_index(["authorId", "slug"])
}
```

`EntityDef::new` takes the logical name and the table, and `FieldDef::new` the logical name, the column and the [type](../reference/field-types.md).

A field of the type `Id` that refers to nothing is the primary key. There can be only one.

## What a field can say

| Method | Effect | Without it |
|---|---|---|
| `with_required(false)` | May be empty | Required |
| `with_max_length(n)` | Limits text | No limit. 255 if it is indexed |
| `with_references(entity, on_delete)` | Points to another entity | - |
| `with_unique(true)`, `with_index(true)` | Creates an index | - |
| `with_default_value(v)`, `with_generated_default(f)` | Used if there is no value | - |
| `with_allowed_values([...])` | Accepts only these | Anything |
| `with_validator(f)` | Checks or cleans up a value | - |
| `with_input(true)` | Clients may send it | They may not |
| `with_returned(false)` | Left out of responses | It is returned |

`with_index` and `with_unique_index` of an entity cover several fields together.

## Find mistakes early

`Schema::check` finds references to entities that don't exist, and circles. Everything that works with migrations calls it for you.
