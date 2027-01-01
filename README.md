# Unischema

**Database tables described in Rust, while the program runs.**

Unischema keeps one description of your tables, to which every part of a program can add. From it, Unischema writes migration files for SQLite, PostgreSQL and MySQL, and checks the database when the application starts. It also reads and writes rows as structs, and handles the fields that others added in requests and responses.

The distinction to an ORM is deliberate: **Unischema owns the description of the tables; you own the queries.** It has no relations, no lazy loading and no query language beyond simple filters.

## Contents

- [Who is this for?](#who-is-this-for)
- [Status](#status)
- [Installation](#installation)
- [Quick start](#quick-start)
- [Describing tables](#describing-tables)
  - [Types](#types)
  - [References and indexes](#references-and-indexes)
  - [Several modules](#several-modules)
  - [Values](#values)
- [Migrations](#migrations)
  - [Writing files](#writing-files)
  - [What becomes of a change](#what-becomes-of-a-change)
  - [Removing something](#removing-something)
  - [Changes by hand](#changes-by-hand)
  - [Moving data](#moving-data)
  - [Checking at startup](#checking-at-startup)
- [Rows](#rows)
  - [The struct](#the-struct)
  - [Queries](#queries)
  - [Values of your own](#values-of-your-own)
  - [Encryption](#encryption)
  - [Errors and transactions](#errors-and-transactions)
- [Requests](#requests)
  - [Reading a body](#reading-a-body)
  - [Reporting errors](#reporting-errors)
  - [Responses](#responses)
  - [OpenAPI](#openapi)
- [Limits](#limits)
- [Development](#development)
- [License](#license)

## Who is this for?

Unischema helps if the tables are **not known when the program is compiled**:

- Plugins or modules add fields to the tables of others, or bring their own.
- Applications that use your library choose the names of its tables and columns.
- A library with tables has to work with whichever database its users have.

If all your tables are known, handwritten migrations with SQLx or Diesel are simpler.

## Status

Unischema is in development, driven by the needs of the Authr library, and not published yet. Authr uses all of it. **Any release can contain breaking changes** until 1.0. [PLAN.md](PLAN.md) has the history and the decisions.

The minimum supported Rust version is 1.100.

## Installation

Unischema expects the repositories of [Uniquery](https://github.com/joatloa/uniquery), [Unidatabase](https://github.com/joatloa/unidatabase) and [Uniroute](https://github.com/joatloa/uniroute) next to its own, until they are published:

```toml
[dependencies]
unischema = { path = "../unischema", features = ["migrate", "rows", "http"] }

[patch.crates-io]
uniquery = { path = "../uniquery" }
```

| Feature | Enables |
|---|---|
| none (default) | Describing tables, and checking values |
| `migrate` | Migration files, the check at startup and `create_tables` |
| `rows` | `#[derive(Entity)]`, and reading and writing rows |
| `http` | Additional fields in requests, responses and the OpenAPI document, with Uniroute |

A library that only adds to a schema needs none of them.

## Quick start

A struct describes a table and holds its rows:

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

`create_tables` is made for trying things out. An application with data uses [migration files](#migrations).

The pool can be any that Unidatabase supports: SQLx or Diesel Async, with SQLite, PostgreSQL or MySQL. Enable the matching feature of Unidatabase, here `sqlx-sqlite`.

[`examples/notes`](examples/notes) is a small application with everything: a table, a second module that adds a field to it, generated files and an endpoint. Run it with `cargo run --example notes --all-features`.

## Describing tables

[Structs](#rows) describe most tables. This section shows the description itself, which also works without a struct.

An entity is a table, and a field is a column. Both have two names:

| Name | Used in | Can change |
|---|---|---|
| Logical, such as `authorId` | Code, errors and the snapshot | No |
| Table or column, such as `author_id` | SQL | Yes, it is then renamed |

Fields are required, returned in responses and not accepted from clients, unless you say otherwise.

### Types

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

An indexed string without a length gets one of 255 characters, because MySQL cannot index `text`.

### References and indexes

```rust
use unischema::{EntityDef, FieldDef, FieldType, OnDelete, SchemaError};

fn note() -> Result<EntityDef, SchemaError> {
    EntityDef::new("note", "notes")
        .with_field(FieldDef::new("id", "id", FieldType::Id))?
        .with_field(
            FieldDef::new("authorId", "author_id", FieldType::Id)
                .with_references("user", OnDelete::Cascade)
                .with_index(true),
        )?
        .with_field(FieldDef::new("slug", "slug", FieldType::String).with_max_length(80))?
        // Each author can use a slug once.
        .with_unique_index(["authorId", "slug"])
}
```

A field of type `Id` that references nothing is the primary key. Each entity has at most one.

An entity can reference itself, but entities cannot reference each other in a circle, since none of them could be created first. `Schema::check` finds such mistakes, and everything in `migrate` calls it.

### Several modules

Every module adds to the same `Schema`. `set_registrant` names whoever is next, so that a conflict shows both sides:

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

`EntityDef::with_reserved_names` keeps later fields from having certain names, such as the keys of a JSON body that they become part of.

### Values

A field also knows which values it accepts. `check` returns the value to store:

```rust
use serde_json::json;
use unischema::{FieldDef, FieldType};

let name = FieldDef::new("name", "name", FieldType::String)
    .with_max_length(20)
    .with_validator(|value| match value.as_str().map(str::trim) {
        None | Some("") => Err("must not be empty".to_owned()),
        Some(name) => Ok(name.into()),
    });

assert_eq!(name.check(json!(" Ada ")), Ok(json!("Ada")));
assert_eq!(
    name.check(json!(" ")).unwrap_err().to_string(),
    "Field 'name' must not be empty"
);
```

Defaults are set with `with_default_value` and `with_generated_default`. They are applied in Rust, and never become part of the table.

## Migrations

### Writing files

The names and plugins only exist in your code, so an external command cannot write the files. A test does:

```rust,no_run
use unischema::{Schema, migrate::{Dialect, Migrations}};

fn schema() -> Schema {
    // The same schema that the application uses.
    Schema::new()
}

#[test]
fn migrations_are_up_to_date() {
    Migrations::sqlx("migrations", Dialect::Postgres)
        .name("app")
        .sync(&schema())
        .unwrap();
}
```

On your computer, it writes what is missing. No database is needed:

```text
migrations/
  20270105120000_app.up.sql
  20270105120000_app.down.sql
  app.schema.json               the tables after the last file
```

Review the files, commit all of them, and run them with `sqlx migrate run`. For Diesel, use `Migrations::diesel` and `diesel migration run`. Both can be mixed with files that you wrote yourself.

If the environment variable `CI` is set, the test writes nothing and fails if something is missing. `read_only` overrides this.

### What becomes of a change

The schema is compared with the snapshot, `app.schema.json`, by logical name:

| Change | Result |
|---|---|
| New entity, field or index | It is created |
| Same logical name, other table or column | It is renamed |
| New required field with a fixed default | Existing rows get the default |
| New required field without one, or a unique one | Existing rows have no value, and the file says so |
| Index is gone | It is dropped |
| Optional field becomes required | Nothing, since Rust checks it |
| Entity or field is gone | [Nothing at first](#removing-something) |
| Other type, length or reference, or a required field becomes optional | [Refused](#changes-by-hand), unless the column already accepts `NULL` |

### Removing something

Tables and columns that are gone from the schema stay in the database, for example after a plugin was removed. `sync` returns them in `unused`. To drop them **with their data**, set `allow_drops(true)`.

If such a column is `NOT NULL`, new rows could not be inserted any more, so `sync` refuses the change without `allow_drops`.

### Changes by hand

SQLite cannot change the type of a column without copying the table, so Unischema does not do it for any database. `sync` fails and explains what to do:

1. Write a migration that changes the column.
2. Make the same change in the snapshot. The error names the key, such as `length`.

This is also how to change a logical name: replace it in the snapshot. Otherwise, it looks like one field that is gone and another one that is new.

### Moving data

A data step is SQL that runs once, in the next file and after its other changes. Its placeholders follow the names that the application chose:

```rust
use unischema::{Schema, SchemaError};

fn register(schema: &mut Schema) -> Result<(), SchemaError> {
    schema.data_step(
        "profile/copy-names",
        "UPDATE {user} SET {user.displayName} = {user.name}",
    )
}
```

The snapshot remembers the identifier. A new database does not get the step, because it has no old data. Undoing the migration does not undo the step.

### Checking at startup

```rust,no_run
use sqlx::PgPool;
use unischema::{Schema, migrate::{MigrateError, check}};

async fn start(pool: &PgPool, schema: &Schema) -> Result<(), MigrateError> {
    check(pool, schema).await

    // Start the server...
}
```

`check` only reads. It lists every table, column, index and reference that is missing, and columns that are `NOT NULL` although the field is optional. It does not compare types, and ignores what the database has in addition.

## Rows

`#[derive(Entity)]` describes a table by a struct, and `Table` runs its queries.

### The struct

Every field is a required column with its own name, or an optional one if its type is an `Option`. `#[entity(...)]` on the struct accepts `name`, `table`, and `index(a, b)` and `unique(a, b)` over several fields. `#[field(...)]` accepts:

| Attribute | Effect |
|---|---|
| `id` | The primary key, which one field has to be |
| `column = "..."` | Another column name |
| `references = "user"` | The ID of another entity, with `on_delete = "cascade"`, `"set_null"` or `"restrict"` (default) |
| `unique`, `index` | An index over the field |
| `max_length = 100` | The length of a string |
| `encrypted` | A string that goes through a [cipher](#encryption) |
| `created_at`, `updated_at` | A `DateTime<Utc>` that is set on its own |
| `additional` | The values of the fields that others added, as `AdditionalFields` |
| `skip` | Not stored, and `Default` when a row is read |

`schema.register::<Note>()` adds the description to a schema. To let an application rename things, use `schema.register_entity(overrides.apply_entity(Note::describe()?)?)`.

### Queries

Create a `Table` once, when the application starts. Its methods run on a pool, `&mut &pool`, a connection or a transaction:

| Method | Does |
|---|---|
| `find`, `find_one` | Reads the rows that match a filter |
| `lock` | Like `find`, and locks the rows until the transaction ends |
| `insert` | Adds a row, and sets its timestamps and defaults |
| `update(id).set(..).execute(..)` | Changes single fields. `only_if` adds a condition |
| `update_where(filter)` | The same for every row that matches |
| `save` | Writes the whole row. Lock it first |
| `save_changes` | Writes and checks only what differs from the row as it was read |
| `delete` | Deletes the rows that match a filter |
| `select`, `fetch` | Starts a Uniquery `Select` with the right names, and reads its rows |
| `columns`, `split` | Read several joined tables at once |

Each field has a constant, such as `Note::TITLE`, for filters and updates. A value of another type does not compile:

```rust
use unischema::rows::{Entity, RowError, Table};
use uniquery::col;

#[derive(Entity)]
struct Note {
    #[field(id)]
    id: String,
    title: String,
    stars: i64,
}

async fn example(notes: &Table<Note>, pool: &sqlx::PgPool) -> Result<(), RowError> {
    let mut db = pool;

    // ----- Filters
    let good = Note::STARS.gte(4).or(Note::TITLE.eq("Favorite"));
    let _good = notes.find(&mut db, good).await?;

    // ----- Updates, Which Return Whether There Was Such a Row
    let _is_updated = notes
        .update("1")
        .set(Note::STARS, 5)
        .only_if(Note::STARS.lt(5))
        .execute(&mut db)
        .await?;

    // ----- Everything Else
    let query = notes
        .select()
        .order_by(col(notes.column(Note::STARS)).desc())
        .limit(10);
    let _best = notes.fetch(&mut db, query).await?;

    Ok(())
}
```

Filters treat `NULL` like any other value: `eq(None)` finds it, and `ne(1)` includes it.

### Values of your own

Fields can be `bool`, `i32`, `i64`, `u32`, `f64`, `String`, `Vec<u8>`, `Uuid`, `DateTime<Utc>`, `serde_json::Value`, or an `Option` of these. Implement `Stored` for a type that is stored as one of them:

```rust
use unischema::rows::Stored;

#[derive(Clone)]
struct Email(String);

impl Stored for Email {
    type As = String;
}

impl From<Email> for String {
    fn from(email: Email) -> Self {
        email.0
    }
}

impl TryFrom<String> for Email {
    type Error = &'static str;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        if text.contains('@') { Ok(Self(text)) } else { Err("not an email address") }
    }
}
```

### Encryption

Fields with `encrypted` go through your implementation of `Cipher`. It gets the entity, the field and the ID of the row, so that it can reject a value that was moved. An entity with such fields needs `Table::with_cipher`: `Table::new` does not compile. Encrypted fields cannot be used in filters.

### Errors and transactions

`RowError::Conflict` names the field whose value is taken, and `RowError::Field` is an additional field that was rejected. `transaction` starts a transaction that every error rolls back. The error can be a `RowError`, or a type of your own that it converts into:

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

## Requests

A handler knows the keys of its own request body, but not the fields that the application and plugins added to an entity. These **additional fields** are those that were added after the entity was registered:

```rust
use unischema::{EntityDef, FieldDef, FieldType, Schema, SchemaError};

fn schema() -> Result<Schema, SchemaError> {
    let mut schema = Schema::new();
    // The fields of the entity itself come first...
    schema.register_entity(
        EntityDef::new("user", "users")
            .with_field(FieldDef::new("id", "id", FieldType::Id))?
            .with_field(FieldDef::new("name", "name", FieldType::String))?,
    )?;

    // ...and additional ones later.
    schema.require_entity_mut("user")?.add_field(
        FieldDef::new("locale", "locale", FieldType::String)
            .with_required(false)
            .with_input(true),
    )?;

    Ok(schema)
}
```

### Reading a body

`Input` is an extractor for [Uniroute](https://github.com/joatloa/uniroute). It gives the known keys to a struct, and checks the others against the entity. `#[derive(Entity)]` names the entity already; without it, implement `EntityName`:

```rust
use serde::Deserialize;
use unischema::{EntityName, Schema, http::{Input, Update}};
use uniroute::{Endpoint, Method, RouteError, Router};

struct User;

impl EntityName for User {
    const NAME: &'static str = "user";
}

#[derive(Deserialize)]
struct UpdateUserRequest {
    name: Option<String>,
}

async fn update_user(input: Input<UpdateUserRequest, User, Update>) -> String {
    let (body, additional) = input.into_parts();

    format!("name: {:?}, {} more", body.name, additional.len())
}

fn router(schema: Schema) -> Result<Router, RouteError> {
    Router::new().app_data(schema).endpoint(
        Endpoint::path("/user")
            .method(Method::PATCH)
            .handler(update_user),
    )
}
```

| | `Create` | `Update` |
|---|---|---|
| Unknown field, or one without `with_input(true)` | Rejected | Rejected |
| Value of the wrong type, or that the validator rejects | Rejected | Rejected |
| Field that was not sent | Gets its default, or is rejected if it is required | Left out |

The struct cannot use `#[serde(flatten)]`, and no additional field can have the name of one of its keys. Call `Input::<UpdateUserRequest, User, Update>::check(&schema)` when the application starts to find such mistakes. Otherwise, every request fails with status 500.

For values that do not come from a JSON body, use `client_input`.

### Reporting errors

A rejected field is a `FieldError`, with a stable code, the name of the field and a message:

```rust
use serde_json::json;
use unischema::FieldError;
use uniroute::{HttpResponse, Router};

let router = Router::new().on_error(|error, _request| async move {
    match error.downcast_ref::<FieldError>() {
        Some(field) => HttpResponse::build(error.status()).json(json!({
            "code": field.code(),
            "field": field.field,
            "message": field.to_string(),
        })),
        None => HttpResponse::build(error.status()).finish(),
    }
});
```

| Code | Meaning |
|---|---|
| `FIELD_UNKNOWN` | Nobody declared the field |
| `FIELD_READ_ONLY` | Clients may not set it |
| `FIELD_REQUIRED` | It is required, but was not sent |
| `FIELD_INVALID` | The value is not accepted |

`Input` is read before the handler runs. If the handler has to reject a request for another reason first, for example because nobody is signed in, take a `Result<Input<..>, UnirouteError>` and look at it afterwards.

### Responses

`returned_fields(entity, &fields)` leaves out what has `with_returned(false)`, and sets missing values to `null`. Flatten the result into your response.

### OpenAPI

Give each `Input` an alias, and use it as the `request_body` of `#[utoipa::path]`:

```rust,ignore
type UpdateUserInput = Input<UpdateUserRequest, User, Update>;

#[utoipa::path(patch, path = "/user", request_body = UpdateUserInput, responses(...))]
async fn update_user(input: UpdateUserInput) { /* ... */ }
```

It refers to a component that depends on the schema. `openapi_components(entity)` builds these components, which you add to the document of the router: `UserCreateFields`, `UserUpdateFields` and `UserFields`. For responses, `AdditionalFieldsOf` stands for the last one.

## Limits

- Relations, joins and aggregates are written with Uniquery, starting from `Table::select`.
- MySQL 8.0.19 or newer is required, for renaming columns and dropping constraints. MariaDB is not tested.
- MySQL commits every statement on its own. If a file fails halfway, continue it by hand.
- Undoing a migration restores tables and columns, but not their data. Columns accept `NULL` afterwards.
- If two branches change the snapshot, take one side, delete the files that your branch generated, and run the test again.
- After a table or column was renamed, `RowError::Conflict` does not name the field any more, because the index keeps its old name.
- Composite primary keys, checks, views and database defaults are not supported. Write them by hand, next to the generated files.

## Development

The tests for SQLite need no server:

```sh
cargo test --all-features
```

For PostgreSQL and MySQL, start the containers and set the server URLs:

```sh
docker compose up -d --wait

export POSTGRES_URL=postgres://postgres:1234@127.0.0.1:15432/unischema_test
export MYSQL_URL=mysql://root:1234@127.0.0.1:13306/unischema_test

cargo test --all-features
```

Without these variables, server tests are skipped locally and fail in CI. Every test runs through SQLx and through Diesel.

The generated SQL is stored in `tests/migrate/sql`. If a change to it is intended, update it and review the difference:

```sh
UPDATE_SQL=1 cargo test --all-features --test migrate sql::
```

## License

Unischema is distributed under the [MIT license](LICENSE).
