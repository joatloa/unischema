---
title: Quick start
description: Describe a table, create it, and store a row.
icon: play
---

```rust
use chrono::{DateTime, Utc};
use sqlx::sqlite::SqlitePoolOptions;
use unischema::{Schema, migrate::create_tables, rows::{Entity, Table}};
use uuid::Uuid;

#[derive(Entity)]
#[entity(table = "notes")]
struct Note {
    #[field(id)]
    id: Uuid,

    #[field(max_length = 100)]
    title: String,

    done: bool,

    #[field(created_at)]
    created_at: DateTime<Utc>,
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut pool = SqlitePoolOptions::new()
        .max_connections(1)
        .connect("sqlite::memory:")
        .await?;

    let mut schema = Schema::new();
    schema.register::<Note>()?;
    create_tables(&pool, &schema).await?;

    let notes = Table::<Note>::new(&schema)?;
    let mut note = Note {
        id: Uuid::new_v4(),
        title: "Hello".to_owned(),
        done: false,
        created_at: DateTime::default(), // Set by `insert`.
    };
    notes.insert(&mut pool, &mut note).await?;

    let open = notes.find(&mut pool, Note::DONE.eq(false)).await?;
    assert_eq!(open[0].title, "Hello");

    Ok(())
}
```

## What happened

<Steps>
  <Step title="The struct described a table">`Note` became the table `notes`, with a column for each field. The ID is the primary key.</Step>
  <Step title="The schema collected it">`register` added the description to the schema. Other modules could have added fields here.</Step>
  <Step title="The table was created">`create_tables` ran the SQL for SQLite. The same code works on PostgreSQL and MySQL.</Step>
  <Step title="A row was stored and found">`insert` also set `created_at`. In `find`, `Note::DONE` is a constant that the macro made for the column.</Step>
</Steps>

<Callout type="warning" title="Only for trying things out">
`create_tables` needs a database that has none of the tables. An application with data uses [migration files](../migrations/write-files.md).
</Callout>

## See everything together

[`examples/notes`](https://github.com/joatloa/unischema/tree/main/crates/unischema/examples/notes) is a small application with a table, a second module that adds a field to it, generated files and an endpoint. Run it in the repository:

```bash
cargo run --example notes --all-features
```
