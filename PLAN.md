# Implementation plan

How `unischema` gets built, and how Authr moves onto it afterwards. [RUNTIME_SCHEMA.md](RUNTIME_SCHEMA.md) explains what it does and why.

**The approach:** `unischema` is finished first, without touching Authr. Authr then moves onto it in one step.

So that it still fits Authr in the end, milestones 1 to 5 were tested with copies of Authr's tables, endpoints and queries. After milestone 6, the tests only cover the library itself, with examples of their own. The earlier ones are in the Git history.

All milestones are done.

| Milestone | Result |
| --- | --- |
| [0. Repository](#0-repository) | An empty crate with CI |
| [1. Core](#1-core) | Tables and fields |
| [2. SQL](#2-sql) | A comparison of two schemas, as SQL |
| [3. Migration files](#3-migration-files) | Files, the startup check, `create_tables` |
| [4. Requests](#4-requests) | `Input`, OpenAPI, responses |
| [5. Rows](#5-rows) | The derive macro and its operations |
| [6. Finish](#6-finish) | Documentation and an example without authentication |
| [7. Authr](#7-authr) | Authr uses all of it |

## Decisions

These answer the open questions of the design:

| Question | Decision |
| --- | --- |
| Name and place | `unischema`, in this repository from the start |
| Booleans | `BOOLEAN` everywhere |
| Snapshots | One per call of `Migrations`, named after it: `authr.schema.json` |
| `create_tables()` in production | Allowed |
| Undo files | Always |

And these are new:

| Question | Decision | Why |
| --- | --- | --- |
| Defaults in the database | None | Every row is written through Rust, which already sets timestamps and defaults. This removes the largest difference between today's three scripts |
| `NOT NULL` | Only in `CREATE TABLE` | SQLite cannot add such a column to a table with rows. Required fields are checked in Rust anyway |
| Tables that refer to each other in a circle | Rejected | SQLite cannot add a foreign key later. A table may refer to itself |
| Changes to Uniquery, Unidatabase and Uniroute | None expected | See below |

Decided while building milestones 0 to 3:

| Question | Decision | Why |
| --- | --- | --- |
| Which database the files are for | A second argument: `Migrations::sqlx(directory, Dialect::Postgres)` | A schema does not know it. Authr can pass `<P as Backend>::DIALECT` |
| Unused columns that are `NOT NULL` | Refused, unless drops are allowed | New rows could not be inserted any more. It happens when a plugin is removed that was there when the tables were created |
| A required field becomes optional | Refused, if its column is `NOT NULL` | SQLite cannot change it |
| A string gets its first index, and has no length | Refused | Its column would change from `text` to `varchar(255)`. `with_max_length` from the start avoids it |
| Order of drops | Last, after data steps | A data step can still read the old columns |
| Tests that write files | `Migrations::read_only(false)` | Otherwise they fail in CI |

Decided while building milestone 4:

| Question | Decision | Why |
| --- | --- | --- |
| Which fields of an entity are additional | Those added after `register_entity` | Authr's own fields must not appear in requests twice. **In milestone 7, Authr has to add the application's fields after it registers `user` and `session`**, not before |
| What `E` is before there is a derive macro | The trait `EntityName`, which only has the logical name | Milestone 5 can build on it, or be left out |
| A required field that nothing can supply | Found by `Input::check` for `Create`, not by `Schema::check` | Only a request that creates a record needs a value. Authr checks it at startup, and has to call `Input::check` for that |
| Names of the OpenAPI components | `UserCreateFields`, `UserUpdateFields`, `UserFields` | They follow from the entity. In Authr, they replace `SignUpAdditionalFields` and the others |
| Order of errors | Additional fields are checked before the handler runs | Authr checks the session, the email and the name first. To keep that, a handler takes `Result<Input<..>, UnirouteError>` |

Decided while building milestones 5 and 6:

| Question | Decision | Why |
| --- | --- | --- |
| Types that convert | The trait `Stored`, instead of an attribute on each field | `UserId` is used in many entities, and `Option<UserId>` works too |
| Writing a whole row | `Table::save`, next to `update` | Most of Authr's updates lock a row, change the struct and write it back |
| Additional times in JSON | With up to six decimals | Authr writes three, and loses the rest. **In milestone 7, clients see longer times in additional fields** |
| Columns without a field in the struct | Added to `Entity::describe()` before it is registered | Such as a lock that no response should show |

Decided while building milestone 7:

| Question | Decision | Why |
| --- | --- | --- |
| Changing a row that was read | `Table::save_changes`, which writes and checks only what differs | `save` checks every additional field again. A user whose old value breaks a newer rule could not even change their name |
| Errors of transactions | The function `transaction`, for any error that a `RowError` converts into | Authr's operations fail with errors of their own |
| More of `Table` | `update_where`, `columns` and `split` for joins, `check_additional` | Passwords, signed-in requests and hooks need them |
| Sessions | An internal struct, `SessionRow` | The database has the hash of the token and the lifetime in seconds. The public `Session` has neither |
| Refresh lock of accounts | A column without a field in the struct, claimed with `only_if` | Nothing else needs it |
| Names of columns to rename | The enums, such as `UserField`, stay | A typo does not compile |
| Order of errors at sign-up | A wrong additional field is reported before a wrong email or name | `Input` checks the fields before the handler sees the body. A disabled sign-up and a missing session still come first |

## What I tested

A throwaway program built the statements that milestone 2 needs with Uniquery, for all three databases, and ran those for SQLite:

- All 13 kinds of statement can be generated, and all ran on SQLite. The SQL for PostgreSQL and MySQL was only read, not run.
- SQLite updates foreign keys and indexes by itself when a table or column is renamed.

It also showed what to watch out for:

| Finding | Consequence |
| --- | --- |
| Uniquery writes `ADD COLUMN ... REFERENCES`. MySQL before 9.0 accepts that and **silently creates no foreign key** | On MySQL, add the constraint in a statement of its own. SQLite needs the opposite, because it cannot add one later |
| Filling existing rows uses bound parameters, which a file cannot contain | Write the value as a literal. Authr's `literal` in `inspect.rs` does this |
| An index keeps its name when its table is renamed | The snapshot stores the names of indexes, instead of deriving them again |

## Structure

```text
unischema/
  Cargo.toml          features: migrate, rows, http
  derive/             unischema-derive
  src/
    schema/           always:  Schema, EntityDef, FieldDef, FieldType, Owner, Overrides, errors
    migrate/          snapshot, diff, sql, literal, files, check, template
    rows/             the Entity trait, operations, values, Cipher, errors
    http/             Input, returned fields, OpenAPI
  tests/              per part, against SQLite, PostgreSQL and MySQL
  examples/notes      no authentication: notes with fields of a second module
```

It uses the same tools as the other repositories: Rust 1.100, `deny.toml`, `compose.yml`, and a `ci.yml` like Unidatabase's. SQLx and Diesel are only needed for tests, since everything runs through Unidatabase.

## 0. Repository

- [x] Add `Cargo.toml`, `LICENSE`, `README.md`, `CHANGELOG.md`, `.gitignore`, `deny.toml`, `compose.yml` and `ci.yml`.
- [x] Refer to the sibling repositories by path, as Authr does.

## 1. Core

- [x] Copy the files from `authr_core/src/schema`, with their tests, and rename:

  | In Authr | Here |
  | --- | --- |
  | `AuthrDatabaseSchema` | `Schema` |
  | `EntitySchema`, `FieldSchema` | `EntityDef`, `FieldDef` |
  | `SchemaOverrides` | `Overrides` |
  | `SchemaOwner` | `Owner`, which is only a name. Authr creates "Authr", "the application" and "plugin 'x'" |

- [x] Add what only the SQL knows today: `FieldType::Id`, `max_length`, `references` with `ON DELETE`, and indexes over several columns.
- [x] Add reserved names per entity, which `validate_fields` in `authr_plugins` checks today.
- [x] Order entities by their references, and reject circles.
- [x] Describe Authr's tables in `tests/auth_schema`.

**Done when** the copied tests pass, and the four tables can be described completely, including what only the SQL scripts say today.

## 2. SQL

Everything here is a pure function, without a database or files.

- [x] **Snapshot:** entities and fields by logical name, with their table, column, type, nullability, references and named indexes. It is JSON with a version number and sorted keys, so that differences are easy to read.
- [x] **Compare:** snapshot and schema become a list of changes: create, rename, add a column or index, drop an index, unused, or refused with a reason.
- [x] **SQL:** each change becomes one or more statements with Uniquery, together with those that undo it.

**Types**

| Field | SQLite | PostgreSQL | MySQL |
| --- | --- | --- | --- |
| ID, reference | `varchar(36)` | `varchar(36)` | `varchar(36)` |
| String with a length, or indexed | `varchar(n)`, or 255 | `varchar(n)`, or 255 | `varchar(n)`, or 255 |
| Other strings, encrypted values | `text` | `text` | `text` |
| Integer | `integer` | `bigint` | `bigint` |
| Float | `real` | `double precision` | `double` |
| Boolean | `boolean` | `boolean` | `boolean` |
| Date and time | `timestamp` | `timestamp(6)` | `datetime(6)` |
| JSON | `text` | `jsonb` | `json` |
| Bytes | `blob` | `bytea` | `longblob` |

**Tests**

- [x] The SQL of every kind of change is compared with a stored copy, per database. A change to it then shows up in the review.
- [x] Every kind of change runs on every database **with rows in the tables**. The rows, foreign keys and indexes are checked afterwards, and once more after undoing it.
- [x] The tables generated for `auth_schema` are compared with those that Authr's scripts create, on each database. Only the differences decided above may remain.
- [x] For random pairs of schemas, updating a database from the first to the second gives the same tables as creating the second directly.

**Done when** these tests pass on all three databases. If the types or the comparison need many exceptions, this is the point to stop and rethink.

## 3. Migration files

- [x] `Migrations::sqlx(directory)` and `Migrations::diesel(directory)`, with `sync(&schema)`:
  1. Read the snapshot, and compare.
  2. Without changes, return.
  3. With `CI` set, fail and list the changes.
  4. Otherwise write both files and then the snapshot, so that a failure in between only repeats the work.
- [x] `allow_drops`, `name` for the files, and data steps. The renderer for templates is copied from Authr.
- [x] `check(pool, &schema)` reads the tables as `inspect.rs` does, and also compares nullability and references.
- [x] `create_tables(pool, &schema)`: creates everything if none of the tables exist, and otherwise only checks. It uses Unidatabase's migration lock, so that several instances can start at once.
- [x] Confirm with the real `sqlx` and `diesel` commands that they run the files, also next to files of the application without an undo file. Done with `sqlx` 0.8.6 on all three databases, and with `diesel` 2.4.0 on MySQL. The tests run Diesel's library on all three.

- [x] Test the whole life of an application with `auth_schema`: create, add a plugin, rename a column, add a field, remove the plugin.

**Done when** all of that works from generated files on all three databases, without any SQL written by hand.

## 4. Requests

- [x] Copy `client_input`, `returned_fields` and the OpenAPI schemas from Authr.
- [x] `Input<T, E, Create>` and `Input<T, E, Update>`. The known keys of `T` go to the struct, and the others are checked against the fields of `E`. The names of `T` count as reserved, so that a field cannot hide one.
- [x] Find the schema in the router's application data. If it is missing, that is an internal error.
- [x] Rebuild Authr's `/sign-up/email` and `/update-user` as small test endpoints, and copy the cases from its `config/additional_fields.rs`.

**Done when** these endpoints accept, reject and document the same as Authr's, with the same codes and messages.

## 5. Rows

- [x] The trait `Entity`, and `#[derive(Entity)]` for it, with IDs, `encrypted`, `created_at`, `updated_at`, `additional`, and types that convert with `TryFrom`.
- [x] `find`, `insert`, `update`, `delete` and `select`, on pools and in transactions.
- [x] The trait `Cipher`. An entity with encrypted fields cannot be used without one.
- [x] Tests that compile and tests that must not: a value of the wrong type in `set`, two IDs, an unknown attribute.
- [x] Write the queries of Authr's `verifications.rs` and `accounts.rs` with it, as tests. They cover encryption, additional fields, locks and conditional updates.

**Decided:** it stays. The same functions, formatted the same way, without `verify_email`:

| File | Authr today | With `Table` |
| --- | --- | --- |
| `accounts.rs` | 422 lines | 139 lines |
| `verifications.rs` | 250 lines | 104 lines |

What is left is the logic: which row is locked, what is compared, and what changes. The port was only used for this comparison and is not part of the repository. It had three of the six token fields, so a complete one is slightly longer.

## 6. Finish

- [x] The example `notes`, whose fields come from two modules, with generated files and without Authr.
- [x] README with a quick start, the table of changes, and what is not supported.
- [x] The public API is complete and documented. After this, only what Authr turns out to need is changed.

## 7. Authr

Everything in one go, in the order in which the code depends on it. The full test suite runs at the end of each group, not after every change.

**Schema and tables**

- [x] Use `unischema` in `registrar.schema()` and `store.schema()`, and delete `authr_core/src/schema`.
- [x] Add `AuthrBuilder::schema()`, which only runs the step in which plugins register, and `AuthrBuilder::create_tables()`. Without the latter, `build` only checks, and the error says how to write the files.
- [x] Delete `migrations/`, `auth/database/migrations/` and `AuthRegistrar::migrations`.
- [x] Let the test application use `create_tables`, and replace the tests of startup messages.

**Requests**

- [x] Use `Input` in `sign_up_email`, `update_user` and `update_session`, and delete the copied code.

**Rows**, if milestone 5 was kept

- [x] Convert `verification`, `account`, `user` and `session`.
- [x] Encrypted values that were written before still decrypt. A test holds one from today's version.
- [x] `cargo bench -p authr_plugins --bench auth` and the tests that count SQL statements show no difference. The statements are the same. Requests of signed-in users are 7 to 9% faster, sign-ins 3 to 5% slower (about 25 µs), and the OAuth callback is within the noise.

**The rest**

- [x] Add this repository to `.github/actions/setup`.
- [x] Update both examples, the README, `PLUGINS.md` and the changelog.
- [x] Rewrite the display name plugin of the tests, and add one whose table has encryption, a timestamp and JSON.

**Done when** there is no SQL in `authr_plugins` outside of tests, and all its tests pass on every database, also with renamed tables.

## What could go wrong

| Risk | How it would show | Answer |
| --- | --- | --- |
| A generated change loses data | The tests with rows, in milestone 2 | Nothing is dropped without `allow_drops`, and types never change automatically |
| It does not fit Authr after all | Late, in milestone 7 | The copy of its tables, queries and endpoints in the tests. What is still missing then is added here first |
| PostgreSQL or MySQL behave differently than expected | CI, since they need Docker | Run them after every milestone, not only at the end |
| `sqlx` does not accept files with and without undo files together | The check with the real command, in milestone 3 | Write undo files only if the directory already has some |
| The macro turns out too limited for `session` or `account` | Milestone 5 | Leave these by hand. Nothing else depends on it |
