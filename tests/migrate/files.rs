//! Migration files, run by the libraries that they are written for.

use std::{fs, path::Path};

use unidatabase::{Adapter, Backend};
use unischema::{
    Schema,
    migrate::{Dialect, MigrateError, Migrations, check},
};

use crate::{
    cases::{base, string},
    common::{TestPool, on_every_database},
};

on_every_database!(files_update_a_database);

/// The base with one more column for authors.
fn with_column(name: &str) -> Schema {
    let mut schema = base();
    let author = schema.require_entity_mut("author").unwrap();
    author.add_field(string(name).with_required(false)).unwrap();
    schema
}

async fn files_update_a_database<P: TestPool>(pool: P) {
    let directory = tempfile::tempdir().unwrap();
    let directory = directory.path();
    let migrations = P::migrations(directory).name("app");

    // ----- A Handwritten File, Which Cannot Be Undone
    let sql = "CREATE TABLE settings (id INTEGER PRIMARY KEY);";
    if <P as Backend>::ADAPTER == Adapter::Diesel {
        fs::create_dir(directory.join("2020-01-01-000000_settings")).unwrap();
        fs::write(directory.join("2020-01-01-000000_settings/up.sql"), sql).unwrap();
    } else {
        fs::write(directory.join("20200101000000_settings.sql"), sql).unwrap();
    }

    // ----- Create and Change Tables
    for schema in [base(), with_column("bio")] {
        assert_eq!(migrations.sync(&schema).unwrap().files.len(), 2);
        assert!(check(&pool, &schema).await.is_err());
        pool.run_files(directory).await;
        check(&pool, &schema).await.unwrap();
        assert!(migrations.sync(&schema).unwrap().files.is_empty());
    }

    // ----- Undo
    pool.undo_file(directory).await;
    assert!(check(&pool, &with_column("bio")).await.is_err());
    check(&pool, &base()).await.unwrap();
    pool.undo_file(directory).await;
    assert!(check(&pool, &base()).await.is_err());
}

// -------------------- Writing --------------------

fn sqlx(directory: &Path) -> Migrations {
    Migrations::sqlx(directory, Dialect::Sqlite)
        .name("app")
        .read_only(false)
}

/// The names in a directory, in order.
fn names(directory: &Path) -> Vec<String> {
    let entries = fs::read_dir(directory).unwrap();
    let mut names: Vec<_> = entries
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

/// Two changes in the same second still need an order.
#[test]
fn versions_increase() {
    let directory = tempfile::tempdir().unwrap();
    let directory = directory.path();
    fs::write(directory.join("29990101000000_future.sql"), "").unwrap();
    sqlx(directory).sync(&base()).unwrap();
    sqlx(directory).sync(&with_column("bio")).unwrap();

    assert_eq!(
        names(directory),
        [
            "29990101000000_future.sql",
            "29990101000001_app.down.sql",
            "29990101000001_app.up.sql",
            "29990101000002_app.down.sql",
            "29990101000002_app.up.sql",
            "app.schema.json",
        ]
    );
}

#[test]
fn schemas_can_share_a_directory() {
    let directory = tempfile::tempdir().unwrap();

    for name in ["first", "second"] {
        let migrations = sqlx(directory.path()).name(name);
        assert_eq!(migrations.sync(&base()).unwrap().files.len(), 2);
    }
}

// -------------------- Failing --------------------

#[test]
fn nothing_is_written_if_it_is_read_only() {
    let directory = tempfile::tempdir().unwrap();
    let directory = directory.path();

    let error = sqlx(directory).read_only(true).sync(&base()).unwrap_err();
    assert!(matches!(error, MigrateError::OutOfDate(changes) if changes.len() == 2));
    assert!(names(directory).is_empty());

    sqlx(directory).sync(&base()).unwrap();
    sqlx(directory).read_only(true).sync(&base()).unwrap();
}

#[test]
fn nothing_is_written_if_a_change_is_refused() {
    let directory = tempfile::tempdir().unwrap();
    let directory = directory.path();
    sqlx(directory).sync(&with_column("a")).unwrap();
    let before = names(directory);

    let mut schema = base();
    let author = schema.require_entity_mut("author").unwrap();
    author.add_field(string("a").with_unique(true)).unwrap();
    let error = sqlx(directory).sync(&schema).unwrap_err();
    assert!(matches!(error, MigrateError::Refused(_)));
    assert_eq!(names(directory), before);
}

/// Otherwise the next run would add the same migration a second time.
#[test]
fn files_are_removed_if_the_snapshot_cannot_be_written() {
    for migrations in [Migrations::sqlx, Migrations::diesel] {
        let directory = tempfile::tempdir().unwrap();
        let directory = directory.path().to_owned();
        // The snapshot is written here first.
        fs::create_dir(directory.join("app.schema.json.tmp")).unwrap();

        let migrations = migrations(directory.clone(), Dialect::Sqlite).name("app");
        let error = migrations.read_only(false).sync(&base()).unwrap_err();
        assert!(matches!(error, MigrateError::File { .. }));
        assert_eq!(names(&directory), ["app.schema.json.tmp"]);
    }
}

#[test]
fn wrong_settings_are_errors() {
    let directory = tempfile::tempdir().unwrap();
    let directory = directory.path();

    let error = sqlx(directory).name("a/b").sync(&base()).unwrap_err();
    assert!(matches!(error, MigrateError::InvalidName(_)));

    sqlx(directory).sync(&base()).unwrap();
    let other = Migrations::sqlx(directory, Dialect::Postgres).name("app");
    let error = other.sync(&base()).unwrap_err();
    assert!(matches!(error, MigrateError::Snapshot(_)));
}
