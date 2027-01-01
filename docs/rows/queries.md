---
title: Find rows
label: Find
description: Read rows with filters, or with a query of your own.
icon: search
---

Create a `Table` once, when your application starts, and keep it:

```rust
use unischema::{Schema, SchemaError, rows::{Entity, RowError, Table}};

#[derive(Entity)]
struct Note {
    #[field(id)]
    id: String,
    title: String,
    stars: i64,
}

fn open(schema: &Schema) -> Result<Table<Note>, SchemaError> {
    Table::new(schema)
}

async fn good_notes(notes: &Table<Note>, pool: &sqlx::PgPool) -> Result<Vec<Note>, RowError> {
    let mut db = pool;
    let good = Note::STARS.gte(4).or(Note::TITLE.eq("Favorite"));
    notes.find(&mut db, good).await
}
```

`find` returns every row that fits, and `find_one` one of them or none. They run on a pool, a connection or a transaction.

## Filters

The macro makes a constant for each field, such as `Note::STARS`. Comparing it with a value of the wrong type doesn't compile.

| Filter | Finds |
|---|---|
| `eq`, `ne` | The same value, or another one |
| `gt`, `gte`, `lt`, `lte` | Larger or smaller values |
| `is_in([...])` | One of several |
| `a.and(b)`, `a.or(b)` | Both, or at least one |
| `Filter::all()` | Every row |

Empty values behave as you would expect: `eq(None)` finds them, and `ne(1)` includes them. In plain SQL, neither is true.

## Your own query

For sorting, limits and joins, start with `select`. It is a [Uniquery](https://joatloa.github.io/uniquery/) query with the right table and columns. `fetch` runs it:

```rust
use unischema::rows::{Entity, RowError, Table};
use uniquery::col;

#[derive(Entity)]
struct Note {
    #[field(id)]
    id: String,
    stars: i64,
}

async fn best(notes: &Table<Note>, pool: &sqlx::PgPool) -> Result<Vec<Note>, RowError> {
    let mut db = pool;
    let query = notes
        .select()
        .order_by(col(notes.column(Note::STARS)).desc())
        .limit(10);
    notes.fetch(&mut db, query).await
}
```

Use `notes.column(...)` for column names, because the application may have changed them.

To read several joined tables at once, list their columns with `columns`, and take each row apart with `split`.
