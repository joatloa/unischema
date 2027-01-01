---
title: Attributes
description: Everything that you can write on a struct with derive(Entity).
icon: at-sign
---

## On the struct

`#[entity(...)]` accepts:

| Attribute | Effect |
|---|---|
| `name = "..."` | The logical name. Taken from the struct if missing |
| `table = "..."` | The table. Taken from the struct if missing |
| `index(a, b)` | An index over several fields |
| `unique(a, b)` | The same, and no two rows can have the same combination |

## On a field

`#[field(...)]` accepts:

| Attribute | Effect |
|---|---|
| `id` | The primary key, which one field has to be |
| `column = "..."` | Another column name |
| `references = "user"` | The ID of another entity, with `on_delete = "cascade"`, `"set_null"` or `"restrict"` (default) |
| `unique`, `index` | An index over the field |
| `max_length = 100` | The length of a string |
| `encrypted` | A string that goes through a [cipher](../rows/encryption.md) |
| `created_at`, `updated_at` | A `DateTime<Utc>` that is set on its own |
| `additional` | The values of the fields that others added, as `AdditionalFields` |
| `skip` | Not stored, and `Default` when a row is read |
