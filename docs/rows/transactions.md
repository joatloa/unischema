---
title: Transactions and locks
label: Transactions
description: Change several rows together, without getting in each other's way.
icon: lock
---

Everything in `transaction` happens together, or not at all. Any error undoes it:

```rust
use unischema::rows::{Entity, RowError, Table, transaction};

#[derive(Entity)]
struct Counter {
    #[field(id)]
    id: String,
    value: i64,
}

async fn increment(counters: Table<Counter>, mut pool: sqlx::PgPool) -> Result<(), RowError> {
    transaction(&mut pool, async move |tx| {
        for mut counter in counters.lock(tx, Counter::ID.eq("visits")).await? {
            counter.value += 1;
            counters.save(tx, &mut counter).await?;
        }
        Ok(())
    })
    .await
}
```

`lock` is like `find`, but others have to wait until you are done before they can change these rows. Without it, two requests could both read 5 and both write 6.

The error can be a `RowError`, or a type of your own that it converts into.
