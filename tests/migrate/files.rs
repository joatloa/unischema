//! Migration files, run by the tools that they are written for.

use std::{fs, path::Path};

use unidatabase::{Adapter, Backend};
use unischema::{
    FieldType, Overrides, Schema,
    migrate::{Dialect, MigrateError, Migrations, Synced, check},
};

use crate::{
    auth_schema::{add_application_fields, add_plugin, auth_schema, renamed},
    cases::{base, field, string},
    common::{TestPool, dump::dump, on_every_database},
};

on_every_database!(an_application_lives_on_generated_files);

// -------------------- Life of an Application --------------------

/// Writes the files for `schema`, checks that the database needs them, and runs
/// them.
async fn update<P: TestPool>(pool: &P, migrations: &Migrations, directory: &Path, schema: &Schema) {
    let synced = migrations.sync(schema).unwrap();
    assert_eq!(synced.files.len(), 2, "{synced:?}");

    let error = check(pool, schema).await.unwrap_err();
    assert!(matches!(error, MigrateError::Mismatch(_)), "{error}");
    pool.run_files(directory).await;
    check(pool, schema).await.unwrap();

    // ----- Nothing Is Left to Do
    let again = migrations.sync(schema).unwrap();
    assert!(again.files.is_empty() && again.changes.is_empty());
}

async fn an_application_lives_on_generated_files<P: TestPool>(new_pool: impl AsyncFn() -> P) {
    let pool = new_pool().await;
    let directory = tempfile::tempdir().unwrap();
    let directory = directory.path();
    let migrations = P::migrations(directory).name("authr");

    // ----- A Migration of the Application, Without a File to Undo It
    let own = "CREATE TABLE app_settings (id INTEGER PRIMARY KEY);";
    if <P as Backend>::ADAPTER == Adapter::Diesel {
        fs::create_dir(directory.join("2020-01-01-000000-0000_settings")).unwrap();
        fs::write(
            directory.join("2020-01-01-000000-0000_settings/up.sql"),
            own,
        )
        .unwrap();
    } else {
        fs::write(directory.join("20200101000000_settings.sql"), own).unwrap();
    }

    // ----- Create
    let mut schema = auth_schema(&Overrides::new());
    update(&pool, &migrations, directory, &schema).await;

    // ----- Add a Plugin
    add_plugin(&mut schema);
    update(&pool, &migrations, directory, &schema).await;

    // ----- Rename Every Table and Column, Except for the Plugin's
    let mut schema = auth_schema(&renamed());
    add_plugin(&mut schema);
    update(&pool, &migrations, directory, &schema).await;

    // ----- Add Fields
    add_application_fields(&mut schema);
    update(&pool, &migrations, directory, &schema).await;

    // ----- Remove the Plugin, but Keep Its Data
    let mut schema = auth_schema(&renamed());
    add_application_fields(&mut schema);
    let synced = migrations.sync(&schema).unwrap();
    assert!(synced.files.is_empty());
    assert_eq!(synced.unused.len(), 2, "{synced:?}");
    check(&pool, &schema).await.unwrap();

    // ----- Drop Its Data
    let before = dump(&pool).await;
    assert!(before.contains_key("nameHistory"));
    migrations.clone().allow_drops(true).sync(&schema).unwrap();
    pool.run_files(directory).await;
    check(&pool, &schema).await.unwrap();
    assert!(!dump(&pool).await.contains_key("nameHistory"));

    // ----- Undo Everything
    for _ in 0..5 {
        pool.undo_file(directory).await;
    }
    let left: Vec<_> = dump(&pool).await.into_keys().collect();
    assert_eq!(left, ["app_settings"]);
}

// -------------------- Writing --------------------

fn sqlx(directory: &Path) -> Migrations {
    Migrations::sqlx(directory, Dialect::Sqlite)
        .name("app")
        .read_only(false)
}

fn file_names(synced: &Synced, directory: &Path) -> Vec<String> {
    let relative = |file: &std::path::PathBuf| {
        let path = file.strip_prefix(directory).unwrap();
        path.to_string_lossy().replace('\\', "/")
    };

    synced.files.iter().map(relative).collect()
}

/// The version at the start of a name, and the rest.
fn split_version(name: &str) -> (&str, &str) {
    name.split_once('_').unwrap()
}

#[test]
fn files_have_the_names_that_the_tools_expect() {
    // ----- SQLx
    let directory = tempfile::tempdir().unwrap();
    let synced = sqlx(directory.path()).sync(&base()).unwrap();
    let names = file_names(&synced, directory.path());
    let (version, up) = split_version(&names[0]);
    assert_eq!((version.len(), up), (14, "app.up.sql"));
    assert_eq!(names[1], format!("{version}_app.down.sql"));
    assert!(directory.path().join("app.schema.json").exists());

    // ----- Diesel
    let directory = tempfile::tempdir().unwrap();
    let synced = Migrations::diesel(directory.path(), Dialect::MySql)
        .read_only(false)
        .sync(&base())
        .unwrap();
    let names = file_names(&synced, directory.path());
    let (version, up) = split_version(&names[0]);
    assert_eq!(up, "unischema/up.sql");
    assert_eq!(names[1], format!("{version}_unischema/down.sql"));
    let lengths: Vec<_> = version.split('-').map(str::len).collect();
    assert_eq!(lengths, [4, 2, 2, 6, 4], "{version}");
}

/// Two changes in the same second still need an order.
#[test]
fn versions_increase() {
    let directory = tempfile::tempdir().unwrap();
    let directory = directory.path();
    fs::write(directory.join("29990101000000_future.sql"), "").unwrap();
    fs::write(directory.join("notes.txt"), "").unwrap();

    let mut schema = base();
    let mut versions = Vec::new();
    for name in ["a", "b"] {
        let user = schema.require_entity_mut("user").unwrap();
        user.add_field(string(name).with_required(false)).unwrap();
        let synced = sqlx(directory).sync(&schema).unwrap();
        let names = file_names(&synced, directory);
        versions.push(split_version(&names[0]).0.to_owned());
    }

    assert_eq!(versions, ["29990101000001", "29990101000002"]);
}

#[test]
fn schemas_can_share_a_directory() {
    let directory = tempfile::tempdir().unwrap();
    let first = sqlx(directory.path());
    let second = sqlx(directory.path()).name("other");

    assert_eq!(first.sync(&base()).unwrap().files.len(), 2);
    assert_eq!(second.sync(&base()).unwrap().files.len(), 2);
    assert!(first.sync(&base()).unwrap().files.is_empty());
}

// -------------------- Failing --------------------

fn is_empty(directory: &Path) -> bool {
    fs::read_dir(directory).unwrap().next().is_none()
}

#[test]
fn nothing_is_written_if_it_is_read_only() {
    let directory = tempfile::tempdir().unwrap();
    let directory = directory.path();

    // ----- Missing Files
    let error = sqlx(directory).read_only(true).sync(&base()).unwrap_err();
    let MigrateError::OutOfDate(changes) = error else {
        panic!("{error}");
    };
    assert_eq!(changes[0], "Create table 'users' (user)");
    assert!(is_empty(directory));

    // ----- Complete Files
    sqlx(directory).sync(&base()).unwrap();
    sqlx(directory).read_only(true).sync(&base()).unwrap();
}

#[test]
fn nothing_is_written_if_a_change_is_refused() {
    let directory = tempfile::tempdir().unwrap();
    let directory = directory.path();
    let version = |field_type| {
        let mut schema = base();
        let user = schema.require_entity_mut("user").unwrap();
        user.add_field(field("a", field_type)).unwrap();
        schema
    };
    sqlx(directory).sync(&version(FieldType::Integer)).unwrap();
    let count = || fs::read_dir(directory).unwrap().count();
    let before = count();

    let error = sqlx(directory)
        .sync(&version(FieldType::Boolean))
        .unwrap_err();
    assert!(matches!(error, MigrateError::Refused(_)), "{error}");
    assert_eq!(count(), before);
}

/// Otherwise the next run would add the same migration a second time.
#[test]
fn files_are_removed_if_the_snapshot_cannot_be_written() {
    for migrations in [Migrations::sqlx, Migrations::diesel] {
        let directory = tempfile::tempdir().unwrap();
        let directory = directory.path();
        // The snapshot is written here first.
        fs::create_dir(directory.join("app.schema.json.tmp")).unwrap();

        let migrations = migrations(directory.to_owned(), Dialect::Sqlite).name("app");
        let error = migrations.read_only(false).sync(&base()).unwrap_err();
        assert!(matches!(error, MigrateError::File { .. }), "{error}");
        assert_eq!(fs::read_dir(directory).unwrap().count(), 1);
    }
}

#[test]
fn wrong_settings_are_errors() {
    let directory = tempfile::tempdir().unwrap();
    let directory = directory.path();

    // ----- Name
    for name in ["", "a/b", "a.b", "a b"] {
        let error = sqlx(directory).name(name).sync(&base()).unwrap_err();
        assert!(matches!(error, MigrateError::InvalidName(_)), "{error}");
    }

    // ----- Database
    sqlx(directory).sync(&base()).unwrap();
    let other = Migrations::sqlx(directory, Dialect::Postgres).name("app");
    let error = other.sync(&base()).unwrap_err().to_string();
    assert!(error.contains("written for Sqlite"), "{error}");
}
