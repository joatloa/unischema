---
title: Modules and plugins
label: Modules
description: Let several modules add to the same tables, without surprises.
icon: puzzle
---

All modules add to the same `Schema`. This plugin adds a field to a table that belongs to somebody else, and lets the application rename its column:

```rust
use unischema::{EntityDef, FieldDef, FieldType, Overrides, Schema, SchemaError};

/// What a plugin does.
fn register(schema: &mut Schema, overrides: &Overrides) -> Result<(), SchemaError> {
    let bio = FieldDef::new("bio", "bio", FieldType::String).with_required(false);
    schema
        .require_entity_mut("user")?
        .add_field(overrides.apply_field("user", bio))?;

    // Finds typos in the overrides.
    overrides.check(schema)
}

fn main() -> Result<(), SchemaError> {
    let mut schema = Schema::new();
    schema.set_registrant("the application");
    let id = FieldDef::new("id", "id", FieldType::Id);
    schema.register_entity(EntityDef::new("user", "users").with_field(id)?)?;

    // The application chooses another column for the plugin.
    schema.set_registrant("plugin 'profile'");
    let overrides = Overrides::new().column_name("user", "bio", "biography");
    register(&mut schema, &overrides)?;

    // "plugin 'profile' cannot add field 'bio' to entity 'user': plugin 'profile'
    // already declared it"
    assert!(register(&mut schema, &overrides).is_err());

    Ok(())
}
```

## Who did it?

`set_registrant` says who is adding things from now on. If two modules add the same field, the error names both, so that the user knows which plugins don't get along.

## Let applications change names

Accept `Overrides` in the settings of your plugin. The application can then adapt your tables:

| Method | Effect |
|---|---|
| `table_name(entity, table)` | Chooses another table name |
| `column_name(entity, field, column)` | Chooses another column name |
| `hide(entity, field)` | Leaves a field out of responses |

- Apply them with `apply_field` or `apply_entity`, before you register something.
- Call `check` afterwards. It finds misspelled names.
- For a struct, write `schema.register_entity(overrides.apply_entity(Note::describe()?)?)`.

## Reserve names

If some names would cause trouble, such as the keys of your JSON requests, forbid them with `EntityDef::with_reserved_names`. Nobody can then add a field that is called like that.
