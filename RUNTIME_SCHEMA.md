# Runtime schema plan

How to remove the boilerplate around tables, migrations, rows and additional fields. This is the design. [PLAN.md](PLAN.md) has the steps and decisions, and what is done.

**In short:** a crate of its own, `unischema`, describes tables in Rust while the program runs. From that description it

- writes migration files next to the application's code,
- checks the database at startup,
- reads and writes rows, and
- validates additional fields in requests and describes them for OpenAPI.

It extends Unidatabase and Uniroute and knows nothing about Authr. Authr then contains no SQL scripts, and plugins never write any to create their tables.

## Contents

- [The problem](#the-problem)
- [What has to stay possible](#what-has-to-stay-possible)
- [The crate](#the-crate)
- [Describing tables](#describing-tables)
- [Migration files](#migration-files)
- [Rows](#rows)
- [Requests](#requests)
- [What it replaces](#what-it-replaces)
- [What changes for whom](#what-changes-for-whom)
- [Steps](#steps)
- [Risks](#risks)
- [Alternatives](#alternatives)

## The problem

**Every field is written down many times.** `password_hash` appears in 12 files: in the struct, the list of columns, three SQL scripts, the code that reads a row, and the code that inserts and updates one. The compiler does not notice if they disagree.

**A plugin describes its fields twice**, as a `FieldSchema` and as SQL that has to work on three databases. At least nine of the planned plugins have tables of their own.

**A plugin has no help with rows.** Reading, writing, encryption, timestamps and naming the conflicting field are private to the auth plugin.

**Renaming a column in the configuration fails** once the tables exist. The application has to find out the SQL itself.

**Authr changes the database when it starts.** Nobody sees the SQL before, and the application needs the permission to change tables in production.

## What has to stay possible

- SQLite, PostgreSQL and MySQL, with the application's own SQLx or Diesel pool.
- Names of tables and columns that are only known when the program runs.
- Fields that the application and plugins add, with an owner, defaults, validation, and flags for input and output.
- Conflicts between plugins fail the build and name both.
- Nothing ever drops or overwrites data unless someone asked for it.
- Row locks, conditional updates and transactions stay written by hand.

## The crate

| Part | Contains | Needs |
| --- | --- | --- |
| Core, always there | Tables, fields, owners, overrides, defaults and validation | Nothing from this family |
| `migrate` | Snapshot, comparison, migration files, startup check | Uniquery, Unidatabase |
| `rows` | The derive macro, reading and writing rows | Uniquery, Unidatabase |
| `http` | An extractor for requests, OpenAPI | Uniroute, Utoipa |

```text
unischema ──► authr_core      core only, for `registrar.schema()`
          └─► authr_plugins   migrate, rows, http
```

**What looks specific to Authr, but is not:**

| Authr today | In `unischema` |
| --- | --- |
| `SchemaOwner::{Core, Plugin, Application}` | An owner is a name. Errors about conflicts show it |
| `with_input`, `with_returned` | Any API has fields that clients cannot set, or do not see |
| Encryption with `AuthrCrypto` | A trait `Cipher`, which gets the entity, field and row ID. Authr implements it |

**Rules that keep it small:**

- It never depends on a crate of Authr. An example without authentication is part of its tests.
- No relations, no lazy loading, and no query language. Whatever it does not offer is written with Uniquery.

**Where it lives:** in a repository of its own, like the other three. Authr refers to it by path until both are published.

## Describing tables

```rust
#[derive(Entity)]
#[entity(name = "twoFactor", table = "two_factor")]
pub struct TwoFactor {
    #[field(id)]
    pub id: TwoFactorId,

    #[field(references = "user", on_delete = "cascade", unique)]
    pub user_id: UserId,

    #[field(encrypted)]
    pub secret: String,

    pub verified: bool,

    #[field(created_at)]
    pub created_at: DateTime<Utc>,

    /// What the application and plugins added.
    #[field(additional)]
    pub additional_fields: AdditionalFields,
}
```

The macro produces the description, the conversions from and to a row, and a constant per field, such as `TwoFactor::VERIFIED`. Tables can also be described without it, as with `EntitySchema` today.

Overrides and additional fields are applied to the description, not to the struct. A query always gets the real names from there.

Compared to today, a field also knows whether it is an ID, what it references, and which indexes over several columns it is part of. The SQL scripts are the only place for that now.

A field that is stored differently from how it is used, such as the hash of a session token, is left out of the macro and handled by hand.

## Migration files

### Writing them

An external command cannot do it, because the names and plugins only exist in the application's code. So the application does, in a test or a small command:

```rust
#[test]
fn migrations_are_up_to_date() {
    // The same builder as in `main`, with a pool that does not connect.
    let schema = authr_builder(lazy_pool()).schema().unwrap();

    // Writes what is missing. With `CI` set, it fails instead.
    Migrations::sqlx("migrations", Dialect::Postgres)
        .name("authr")
        .sync(&schema)
        .unwrap();
}
```

`AuthrBuilder::schema()` is new and only runs the step in which plugins register. That step already does not use the database.

The result is plain SQL for the database of the application:

```text
migrations/
  20270105120000_authr.up.sql       creates user, session, account and verification
  20270105120000_authr.down.sql
  20270212090000_authr.up.sql       creates two_factor
  20270212090000_authr.down.sql
  authr.schema.json                 the snapshot
```

`sqlx migrate` or `diesel migration` runs these files, together with those of the application. Both layouts are supported, with a file to undo each change.

### Finding the changes

The snapshot describes the tables as they are after the last file. It is compared with the current description, by **logical** name:

| Change | Result |
| --- | --- |
| New table, field or index | `CREATE TABLE`, `ADD COLUMN`, `CREATE INDEX` |
| Same logical name, other table or column | `RENAME` |
| New required field with a default | Adds the column, and fills existing rows |
| Another type | Refused. The message explains what to write by hand. SQLite would have to copy the whole table |
| Table or field is gone, for example with its plugin | Nothing. It is listed as unused, and dropped only with `allow_drops` |

No database is needed, so it also works in CI and on a plane.

### Moving data

A plugin whose update has to move data adds a step with an ID and SQL. The templates of today stay for this, so that it follows the names that the application chose:

```rust
registrar.schema().data_step("two-factor/hash-codes", "UPDATE {twoFactor} SET ...");
```

It is written into the next file, and the snapshot remembers the ID. An application that starts with the newer version does not get it, because it has no old data.

### At startup

Authr only checks that the tables, columns and indexes exist, as `inspect.rs` does now. If something is missing, the message says to run the test above.

For tests, examples and the quick start, `.create_tables()` creates everything directly. It only works if none of the tables exist, so it cannot replace the files by accident.

## Rows

```rust
let table = Table::<TwoFactor>::with_cipher(store.schema(), cipher)?;

let found = table.find(&mut store.pool(), TwoFactor::USER_ID.eq(user_id)).await?;

table.insert(&mut tx, &mut two_factor).await?;
table.update(two_factor.id).set(TwoFactor::VERIFIED, true).execute(&mut tx).await?;
```

- Works on a pool and in a transaction.
- `insert` and `update` set timestamps, check and store the additional fields, encrypt, and name the field in a conflict.
- `set` only accepts a value of the type of the field.
- `table.select()` returns Uniquery's `Select` with the right names, for locks, joins and everything else.

## Requests

Handlers take the additional fields together with the typed ones:

```rust
#[derive(Deserialize)]
struct UpdateUser {
    name: Option<String>,
}

async fn update_user(body: Input<UpdateUser, User, Update>) { /* ... */ }
```

`Input` reads the JSON, gives the known keys to the struct, and checks the others against the description of `User`: unknown fields, fields that clients cannot set, types and `validate`. With `Create` instead of `Update`, it also fills in defaults and requires required fields. The errors stay `FieldError`, which Authr turns into its codes, such as `FIELD_READ_ONLY`.

The same description produces the OpenAPI schemas, and leaves out of responses what is not `returned`.

## What it replaces

### In `authr_core`

| File | Lines | |
| --- | --- | --- |
| `schema/` | 1,143 | **Moves** to `unischema` and is re-exported. `SchemaOwner` becomes a name |
| `api_error.rs` | | **Stays**, with the conversion from `FieldError` |

### In `authr_plugins`

| Now | Lines | Then |
| --- | --- | --- |
| `migrations/auth/*/*.sql` | 207 | **Gone.** Six scripts, generated by each application for its own database |
| `auth/database/migrations/mod.rs` | 159 | **Gone.** Runs the scripts of Authr and of plugins |
| `auth/database/migrations/inspect.rs` | 335 | **Gone.** The check moves to `migrate`, which also generates the SQL |
| `auth/database/migrations/template.rs` | 202 | **Moves** to `migrate`, for data steps |
| `auth/database/rows.rs` | 282 | **Gone.** Produced by the derive macro. Reading values of additional fields moves to `rows` |
| `auth/database/schema.rs` | 425 | **Mostly gone:** `core_fields!`, `AuthColumns`, `name_conflict` and the general checks of fields. The reserved names of `user` and `session` stay |
| `common/database/values.rs` | 195 | **Moves:** `insert_additional` and `update_additional` to `rows`, `client_input` and `returned_fields` to `http` |
| `common/database/error.rs` | 153 | **Splits:** the kinds of errors and `violated_constraint` move, the conversion to `ApiError` stays |
| `common/database/capabilities.rs` | 22 | **Moves:** `AuthrDatabase` is what every user of `rows` needs |
| `auth/handlers/openapi.rs` | 157 | **Moves** to `http` |
| `auth/config/schema.rs` | 326 | **Mostly gone:** `entity_config!` and `AdditionalField`. `UserSchema` and `SessionSchema` stay as a thin layer, with `map_profile` and `input_field` |
| `AuthRegistrar::migrations` | | **Gone.** Data steps take its place |

In the queries, which have 2,045 lines:

| Now | Then |
| --- | --- |
| `queries/mod.rs`: `insert_into`, `update_table`, `fetch`, `insert`, `update`, `delete`, `lock`, `Abort` | **Moves** to `rows` |
| The lists of `(columns.x.column_name(), value)` in every `create` and `update`, `token_values` | **Gone**, with the calls to `encrypt`, `decrypt` and `timestamp` |
| `find_by_id`, `find_by_user_id`, `delete_by_id` and similar | **One line each** |
| `find_with_user`, `extend`, `claim_refresh`, `finish_refresh`, `unlink`, `reset`, `verify_email`, `purge` | **Stay** written by hand, because their conditions and locks are the point. They get shorter |

In the handlers, `sign_up_email`, `update_user` and `update_session` use `Input` instead of `#[serde(flatten)]` and `client_input`. `UserResponse` and `SessionResponse` get their additional fields from the crate.

**Not replaced:** `AuthDatabaseOperations` and everything in `service/`, `hooks/` and `handlers/` that is not listed. Users of these do not notice the change.

**In numbers:** of the 2,463 lines in the first table, I expect about 400 to stay in Authr. The queries should lose about a third. These are estimates. Much of it moves instead of disappearing, so the total only shrinks once plugins with tables use it.

## What changes for whom

**A plugin**, here the display name plugin from the tests:

```rust
// Today: each field as Rust and as SQL.
schema.require_entity_mut("user")?.add_field(overrides.apply_field("user", field))?;
schema.register_entity(overrides.apply_entity(history)?)?;
overrides.check(schema)?;
registrar.migrations(vec![
    Migration::new("0001_display_name", "ALTER TABLE {user} ADD COLUMN {user.displayName} VARCHAR(255)"),
    Migration::new("0002_name_history", "CREATE TABLE {nameHistory} ( ... )"),
]);
```

```rust
// Then: each field once.
registrar
    .schema()
    .overrides(&self.overrides)
    .field("user", Field::string("displayName").optional().input())?
    .register::<NameHistory>()?;
```

**An application**

- gets migration files, reviews them, and runs them with its own tool,
- adds the test that writes them, or calls `.create_tables()` to try Authr out,
- runs them again after it updates Authr, adds a plugin or renames something, and
- can use `unischema` for its own tables too, but does not have to.

This is one step more than today, where tables appear by themselves. The quick start stays short through `.create_tables()`.

## Steps

See [PLAN.md](PLAN.md).

## Risks

| Risk | Answer |
| --- | --- |
| **It becomes an ORM** | The two rules [above](#the-crate). `select()` is the way out |
| **It is designed for one user.** Authr may shape it in ways that suit nobody else | The example without Authr. It is only published together with Authr 0.2.0, so that mistakes are cheap until then |
| **Another crate to publish.** Its types are in Authr's public API, so a breaking release of one means a breaking release of the other | Keep the core part small, and publish 1.0 of it early |
| **Two branches change the snapshot** | Git reports a conflict. Take one side, delete the own generated file, and run the test again |
| **Someone edits a generated file** | Fine before it ran, as long as the tables end up the same. The startup check notices if they do not |
| **MySQL commits every statement on its own**, so a file can fail halfway | One file per change set, with statements in an order that can be continued by hand. The same is true for handwritten migrations |
| **The macro is hard to maintain** | It only produces descriptions and conversions. Logic lives in normal functions |

## Alternatives

| Option | Why not |
| --- | --- |
| **Create and change tables at startup** (the first version of this plan) | Cannot tell a new table from a renamed one, needs permission to change tables in production, and nobody reviews the SQL |
| **Keep it inside Authr** | Possible, but nothing in it is about authentication, and applications have the same problem with their own tables |
| [SeaORM 2.0](https://www.sea-ql.org/SeaORM/docs/generate-entity/entity-first/) | Tables are fixed when compiling, it has its own connection type, and it does not support Diesel. Its schema sync is meant for development |
| [Vespertide](https://docs.rs/crate/vespertide/0.2.1) | Close in spirit: it compares models and generates SQL for all three databases. But models are JSON files, which cannot contain names and plugins from Rust code |
| [Toasty](https://docs.rs/crate/toasty/0.7.0) | Seems to manage its own connections, from a URL |
| [declare_schema](https://docs.rs/crate/declare_schema/0.0.14), [pgevolve](https://docs.rs/crate/pgevolve/0.4.3) | PostgreSQL only |

The comparison is based on their documentation. None was tried.
