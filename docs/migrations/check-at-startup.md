---
title: Check at startup
description: Stop with a clear message if the database doesn't fit.
icon: shield-check
---

If somebody forgets to run the migrations, you want to know when the application starts, and not when a user gets an error:

```rust,no_run
use sqlx::PgPool;
use unischema::{Schema, migrate::{MigrateError, check}};

async fn start(pool: &PgPool, schema: &Schema) -> Result<(), MigrateError> {
    check(pool, schema).await

    // Start the server...
}
```

The error lists everything at once:

- Missing tables, columns, indexes and references
- Columns that don't accept `NULL`, although the field is optional

It only reads, and never changes anything. It doesn't compare types, and doesn't mind if the database has more than it needs.
