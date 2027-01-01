# Changelog

## 0.1.0

Not released yet.

### Added

- `Schema`, `EntityDef` and `FieldDef`, which describe tables at run time. They come from `authr_core`, and also know IDs, lengths, references and indexes over several fields.
- `Overrides`, with which an application renames and hides what a plugin declares.
- Reserved names, which later fields of an entity cannot have.
- Data steps: SQL that moves existing data once.
- The `migrate` feature:
  - `Migrations` writes files for SQLx and Diesel, with a file to undo each change.
  - `compare` finds the changes between a `Snapshot` and a schema, without a database.
  - `check` compares a database with the schema when the application starts.
  - `create_tables` creates everything in a new database.
- The `rows` feature:
  - `#[derive(Entity)]` describes a table by a struct, with a constant for each column.
  - `Table` finds, locks, inserts, updates, saves and deletes rows, and takes joined rows apart.
  - `transaction` runs a transaction with an error type of your own.
  - `Cipher` encrypts single fields, and `Stored` stores types of your own.
- `EntityDef::additional_fields`: the fields that were added after an entity was registered.
- The `http` feature, for Uniroute:
  - `Input` reads a JSON body with typed and additional fields, and `client_input` checks additional fields from other sources.
  - `returned_fields` leaves out of responses what clients may not see.
  - `openapi_components` describes the additional fields in the OpenAPI document.
