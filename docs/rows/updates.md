---
title: Insert, update and delete
label: Change
description: Change rows, and handle values that are taken.
icon: pencil
---

```rust
use unischema::rows::{Entity, RowError, Table};

#[derive(Entity)]
struct Note {
    #[field(id)]
    id: String,
    title: String,
    stars: i64,
}

async fn example(notes: &Table<Note>, pool: &sqlx::PgPool) -> Result<(), RowError> {
    let mut db = pool;

    let mut note = Note { id: "1".into(), title: "Hello".into(), stars: 4 };
    notes.insert(&mut db, &mut note).await?;

    // Changes single fields. Says whether there was such a row.
    let _changed: bool = notes
        .update("1")
        .set(Note::STARS, 5)
        .only_if(Note::STARS.lt(5))
        .execute(&mut db)
        .await?;

    notes.delete(&mut db, Note::ID.eq("1")).await?;
    Ok(())
}
```

`insert` takes the row as `&mut`, because it fills in times and defaults.

## Which update?

| Method | Writes | Use it |
|---|---|---|
| `update(id)` | The fields that you `set` | Most of the time |
| `update_where(filter)` | The same, for every row that fits | For many rows |
| `save` | The whole row | After you [locked](./transactions.md) it |
| `save_changes` | What differs from the row as you read it | If you change a struct and don't know which fields |

`save` overwrites everything, including what somebody else changed in the meantime. That is why the row should be locked.

## If something is taken

| `RowError` | Meaning |
|---|---|
| `Conflict` | A unique value exists already. It names the field |
| `Field` | The value of an additional field was rejected |

After a table or column was renamed, `Conflict` can't name the field any more, because the index keeps its old name.
