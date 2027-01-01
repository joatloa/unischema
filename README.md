# Unischema

**Describe database tables in Rust, while the program runs, and let plugins extend them.**

**[Read the documentation](https://joatloa.github.io/unischema/)**

Unischema is for libraries and applications whose tables are not known when they are compiled, for example because plugins add fields. It is not an ORM: it owns the description of the tables, and you own the queries.

## Features

- **One description** to which every module can add. Conflicts name both sides.
- **Migration files** for SQLite, PostgreSQL and MySQL, written by a test and run with SQLx or Diesel.
- **A check at startup** that lists everything that is missing in the database.
- **Typed rows:** find, insert, update, lock and delete rows as structs, with optional encryption of single fields.
- **Checked requests:** accept and return the fields that others added, and describe them in OpenAPI.
- **Names that applications choose:** tables and columns can be renamed without losing data.

## Example

```rust
use sqlx::sqlite::SqlitePoolOptions;
use unischema::{Schema, migrate::create_tables, rows::{Entity, Table}};

#[derive(Entity)]
#[entity(table = "notes")]
struct Note {
    #[field(id)]
    id: String,
    #[field(max_length = 100)]
    title: String,
    done: bool,
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut pool = SqlitePoolOptions::new()
        .max_connections(1)
        .connect("sqlite::memory:")
        .await?;

    let mut schema = Schema::new();
    schema.register::<Note>()?;
    create_tables(&pool, &schema).await?; // Applications use migration files.

    let notes = Table::<Note>::new(&schema)?;
    let mut note = Note { id: "1".into(), title: "Hello".into(), done: false };
    notes.insert(&mut pool, &mut note).await?;

    let open = notes.find(&mut pool, Note::DONE.eq(false)).await?;
    assert_eq!(open[0].title, "Hello");

    Ok(())
}
```

Unischema is in development and not published yet. See [Installation](https://joatloa.github.io/unischema/getting-started/installation) for how to use it until then. Rust 1.100 or newer is required.

## License

[MIT](LICENSE)
