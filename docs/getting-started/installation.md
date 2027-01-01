---
title: Installation
description: Add Unischema and choose the parts that you need.
icon: download
---

You need Rust 1.100 or newer.

Unischema isn't on crates.io yet. Clone it next to your project, together with [Uniquery](https://github.com/joatloa/uniquery), [Unidatabase](https://github.com/joatloa/unidatabase) and [Uniroute](https://github.com/joatloa/uniroute), which it uses:

```text
projects/
  unischema/
  uniquery/
  unidatabase/
  uniroute/
  your-project/
```

```toml title="your-project/Cargo.toml"
[dependencies]
unischema = { path = "../unischema", features = ["migrate", "rows"] }

[patch.crates-io]
uniquery = { path = "../uniquery" }
```

## Choose the parts

| Feature | Adds |
|---|---|
| none | Describing tables, and checking values |
| `migrate` | Migration files, the check at startup, and `create_tables` |
| `rows` | `#[derive(Entity)]`, and reading and writing rows |
| `http` | Checking requests and responses, with Uniroute |

A plugin that only adds fields needs none of them.

## Connect a database

Unischema reaches the database through [Unidatabase](https://joatloa.github.io/unidatabase/). Switch on the adapter for your driver there:

```toml
unidatabase = { path = "../unidatabase", features = ["sqlx-sqlite"] }
sqlx = { version = "0.8", features = ["runtime-tokio", "sqlite"] }
```

SQLx and Diesel Async both work, each with SQLite, PostgreSQL and MySQL.
