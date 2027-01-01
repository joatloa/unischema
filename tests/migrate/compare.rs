//! What is left alone or refused, and the snapshot.

use unischema::{
    EntityDef, FieldDef, FieldType, Schema,
    migrate::{Comparison, Dialect, MigrateError, Snapshot, compare},
};

use crate::cases::{base, entity, reference, schema, string};

fn snapshot(schema: &Schema) -> Snapshot {
    let empty = Snapshot::empty(Dialect::Sqlite).unwrap();

    compare(&empty, schema, false).unwrap().snapshot
}

/// Compares two versions of an entity.
fn change(before: Option<FieldDef>, after: Option<FieldDef>, allow_drops: bool) -> Comparison {
    let version = |field| schema([entity("user", "users", []), entity("item", "items", field)]);

    compare(&snapshot(&version(before)), &version(after), allow_drops).unwrap()
}

#[track_caller]
fn assert_refused(comparison: &Comparison, reason: &str) {
    let refused = comparison.refused.join("\n");
    assert!(refused.contains(reason), "{refused}");
    assert!(comparison.changes.is_empty());
    assert!(matches!(comparison.script(), Err(MigrateError::Refused(_))));
}

// -------------------- Refused --------------------

#[test]
fn changes_that_sqlite_cannot_make_are_refused() {
    let a = || string("a").with_max_length(10);

    for (before, after, reason) in [
        (
            a(),
            FieldDef::new("a", "a", FieldType::Integer),
            "from String to Integer",
        ),
        (a(), a().with_max_length(20), "from 10 characters to 20"),
        (string("a"), string("a").with_index(true), "from no limit"),
        (a(), a().with_required(false), "became optional"),
        (
            reference("a", "user"),
            reference("a", "item"),
            "changed what it references",
        ),
    ] {
        assert_refused(&change(Some(before), Some(after), true), reason);
    }
}

#[test]
fn names_of_unused_columns_and_tables_are_not_taken_over() {
    let field = |name: &str| Some(FieldDef::new(name, "x", FieldType::Json).with_required(false));
    assert_refused(&change(field("old"), field("new"), true), "'item.old'");

    let table = |name: &str| schema([EntityDef::new(name, "x")]);
    let comparison = compare(&snapshot(&table("old")), &table("new"), true).unwrap();
    assert_refused(&comparison, "still belongs to 'old'");
}

/// Without a value for it, no row could be inserted any more.
#[test]
fn unused_columns_have_to_accept_null() {
    let required = Some(string("a"));

    assert_refused(&change(required.clone(), None, false), "NULL");
    assert!(change(required, None, true).refused.is_empty());
}

#[test]
fn ids_cannot_change() {
    let version = |id: &str| {
        let id = FieldDef::new(id, "id", FieldType::Id);
        schema([EntityDef::new("a", "a").with_field(id).unwrap()])
    };
    let comparison = compare(&snapshot(&version("id")), &version("key"), true).unwrap();

    assert_refused(&comparison, "is an ID, which cannot be removed");
}

// -------------------- Accepted --------------------

#[test]
fn unused_tables_and_columns_stay() {
    let mut more = base();
    let author = more.require_entity_mut("author").unwrap();
    author
        .add_field(string("bio").with_required(false))
        .unwrap();
    more.register_entity(entity("tag", "tags", [])).unwrap();

    let comparison = compare(&snapshot(&more), &base(), false).unwrap();
    assert!(comparison.changes.is_empty());
    assert_eq!(
        comparison.unused,
        [
            "column 'bio' of table 'authors' (author.bio)",
            "table 'tags' (tag)"
        ]
    );

    // ----- Add Them Again
    let again = compare(&comparison.snapshot, &more, false).unwrap();
    assert!(again.changes.is_empty() && again.unused.is_empty());
}

#[test]
fn optional_fields_can_become_required() {
    let optional = string("a").with_required(false);
    let comparison = change(Some(optional), Some(string("a")), false);

    assert!(comparison.changes.is_empty() && comparison.refused.is_empty());
}

#[test]
fn data_steps_run_once_and_not_in_new_databases() {
    let mut schema = base();
    let before = snapshot(&schema);
    schema.data_step("a", "DELETE FROM {note}").unwrap();

    // ----- Existing Database
    let first = compare(&before, &schema, false).unwrap();
    assert_eq!(first.changes.len(), 1);
    let second = compare(&first.snapshot, &schema, false).unwrap();
    assert!(second.changes.is_empty());

    // ----- New Database
    let empty = Snapshot::empty(Dialect::Sqlite).unwrap();
    let script = compare(&empty, &schema, false).unwrap().script().unwrap();
    assert!(!script.up.contains("DELETE FROM"));
}

#[test]
fn wrong_schemas_are_errors() {
    let empty = Snapshot::empty(Dialect::Sqlite).unwrap();

    let missing = schema([entity("a", "a", [reference("b", "b")])]);
    let error = compare(&empty, &missing, false).unwrap_err();
    assert!(matches!(error, MigrateError::Schema(_)));

    let mut step = base();
    step.data_step("a", "DELETE FROM {nobody}").unwrap();
    let error = compare(&empty, &step, false).unwrap_err();
    assert!(matches!(error, MigrateError::Template(_)));

    let error = Snapshot::empty(Dialect::Other).unwrap_err();
    assert!(matches!(error, MigrateError::UnsupportedDialect));
}

// -------------------- Snapshot --------------------

/// Later versions have to read this format.
#[test]
fn snapshots_are_readable_json() {
    let author = reference("author", "user").with_index(true);
    let snapshot = snapshot(&schema([
        entity("user", "users", []),
        entity(
            "note",
            "notes",
            [author, string("text").with_required(false)],
        ),
    ]));

    let stored = include_str!("snapshot.json").replace("\r\n", "\n");
    assert_eq!(snapshot.to_json(), stored);
    assert_eq!(Snapshot::from_json(&stored).unwrap(), snapshot);
}

#[test]
fn other_formats_are_rejected() {
    for (json, reason) in [
        (r#"{"version": 2, "tables": []}"#, "it has version 2"),
        (r#"{"version": 1}"#, "missing field"),
    ] {
        let error = Snapshot::from_json(json).unwrap_err().to_string();
        assert!(error.contains(reason), "{error}");
    }
}
