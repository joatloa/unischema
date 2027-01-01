//! The SQL of every kind of change, compared with a stored copy.

use std::{fmt::Write, fs};

use unischema::migrate::{Dialect, Snapshot, compare};

use crate::cases::{base, cases};

/// Compares the SQL with `sql/{name}.sql`. If a change is intended, update the
/// files with `UPDATE_SQL=1`, and review the difference.
fn assert_stored(dialect: Dialect, name: &str) {
    // ----- Write Every Case
    let mut sql = String::new();
    let mut write = |title: &str, up: &str, down: &str| {
        writeln!(
            sql,
            "-- ==================== {title} ====================\n"
        )
        .unwrap();
        writeln!(sql, "{up}\n-- ---------- Undo\n\n{down}").unwrap();
    };
    let empty = Snapshot::empty(dialect).unwrap();
    let created = compare(&empty, &base(), false).unwrap();
    let script = created.script().unwrap();
    write("create tables", &script.up, &script.down);
    for case in cases() {
        let change = compare(&created.snapshot, &case.after, true).unwrap();
        let script = change.script().unwrap();
        write(case.name, &script.up, &script.down);
    }

    // ----- Compare
    let path = format!(
        "{}/tests/migrate/sql/{name}.sql",
        env!("CARGO_MANIFEST_DIR")
    );
    if std::env::var_os("UPDATE_SQL").is_some() {
        fs::write(&path, &sql).unwrap();
    }
    // Git may convert the line endings.
    let stored = fs::read_to_string(&path).unwrap().replace("\r\n", "\n");
    assert!(sql == stored, "{name}.sql is not up to date");
}

#[test]
fn sqlite() {
    assert_stored(Dialect::Sqlite, "sqlite");
}

#[test]
fn postgres() {
    assert_stored(Dialect::Postgres, "postgres");
}

#[test]
fn mysql() {
    assert_stored(Dialect::MySql, "mysql");
}
