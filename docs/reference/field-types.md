---
title: Field types
description: What a field can hold, and what it becomes in each database.
icon: shapes
---

| `FieldType` | JSON value | SQLite | PostgreSQL | MySQL |
|---|---|---|---|---|
| `Id` | String of up to 36 characters | `varchar(36)` | `varchar(36)` | `varchar(36)` |
| `String` | String | `text` | `text` | `text` |
| `String`, with a length or an index | String | `varchar(n)` | `varchar(n)` | `varchar(n)` |
| `Integer` | 64-bit integer | `integer` | `bigint` | `bigint` |
| `Float` | Number | `real` | `double precision` | `double` |
| `Boolean` | Boolean | `boolean` | `boolean` | `boolean` |
| `DateTime` | RFC 3339 string | `timestamp` | `timestamp(6)` | `datetime(6)` |
| `Json` | Anything | `text` | `jsonb` | `json` |
| `Bytes` | Array of integers from 0 to 255 | `blob` | `bytea` | `longblob` |

An indexed string without a length gets 255 characters, because MySQL can't index `text`.

## Rust types

In a struct, use these types, or an `Option` of them:

| Rust | `FieldType` |
|---|---|
| `Uuid` or `String`, as an ID | `Id` |
| `String` | `String` |
| `i32`, `i64`, `u32` | `Integer` |
| `f64` | `Float` |
| `bool` | `Boolean` |
| `DateTime<Utc>` | `DateTime` |
| `serde_json::Value` | `Json` |
| `Vec<u8>` | `Bytes` |

For anything else, see [types of your own](../rows/own-types.md).
