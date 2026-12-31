//! The SQL of every kind of change, compared with a stored copy.

use std::{fmt::Write, fs, path::Path};

use unischema::migrate::{Dialect, Snapshot, compare};

use crate::{cases::cases, common::migrate};

/// Compares the SQL with `sql/{name}.sql`. If a change is intended, update the
/// files with `UPDATE_SQL=1 cargo test --all-features`, and review the
/// difference.
fn assert_stored(dialect: Dialect, name: &str) {
    // ----- Write Every Case
    let mut sql = String::new();
    for case in cases() {
        let empty = Snapshot::empty(dialect).unwrap();
        let before = compare(&empty, &case.before, false).unwrap().snapshot;
        let (script, _) = migrate(&before, &case.after, case.allow_drops);

        let title = case.name;
        writeln!(
            sql,
            "-- ==================== {title} ====================\n"
        )
        .unwrap();
        writeln!(sql, "{}\n-- ---------- Undo\n\n{}", script.up, script.down).unwrap();
    }

    // ----- Compare
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("tests/migrate/sql/{name}.sql"));
    if std::env::var_os("UPDATE_SQL").is_some() {
        fs::write(&path, &sql).unwrap();
    }
    // Git may convert the line endings.
    let stored = fs::read_to_string(&path).unwrap().replace("\r\n", "\n");
    for (line, (stored, sql)) in stored.lines().zip(sql.lines()).enumerate() {
        assert_eq!(sql, stored, "{name}.sql:{}", line + 1);
    }
    assert_eq!(sql.lines().count(), stored.lines().count(), "{name}.sql");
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
