//! What is left alone or refused, and the snapshot.

use unischema::{
    FieldDef, FieldType, OnDelete, Schema,
    migrate::{Dialect, MigrateError, Snapshot, compare},
};

use crate::cases::{base, entity, field, reference, schema, string};

fn snapshot(schema: &Schema) -> Snapshot {
    let empty = Snapshot::empty(Dialect::Sqlite).unwrap();

    compare(&empty, schema, false).unwrap().snapshot
}

/// Compares two versions of an entity, and returns why the change is refused.
fn refusal(before: Vec<FieldDef>, after: Vec<FieldDef>, allow_drops: bool) -> String {
    let version = |fields| schema([entity("user", "user", []), entity("item", "item", fields)]);
    let before = snapshot(&version(before));
    let comparison = compare(&before, &version(after), allow_drops).unwrap();

    // ----- Nothing Else Happens Either
    assert!(comparison.changes.is_empty(), "{:?}", comparison.changes);
    assert_eq!(comparison.snapshot, before);
    assert!(matches!(
        comparison.script(),
        Err(MigrateError::Refused(refused)) if refused == comparison.refused
    ));

    comparison.refused.join("\n")
}

// -------------------- Refused --------------------

#[test]
fn changes_that_sqlite_cannot_make_are_refused() {
    let a = || string("a").with_max_length(10);
    let user = || reference("a", "user");

    for (before, after, reason) in [
        (
            a(),
            field("a", FieldType::Integer),
            "from String to Integer",
        ),
        (
            a(),
            a().with_max_length(20),
            "from 10 characters to 20 characters",
        ),
        (
            string("a"),
            string("a").with_index(true),
            "from no limit to 255 characters",
        ),
        (a(), a().with_required(false), "became optional"),
        (
            user().with_required(false),
            field("a", FieldType::Id)
                .with_references("user", OnDelete::SetNull)
                .with_required(false),
            "changed what it references",
        ),
    ] {
        let refused = refusal(vec![before], vec![after], true);
        assert!(refused.contains("'item.a'"), "{refused}");
        assert!(refused.contains(reason), "{refused}");
    }
}

#[test]
fn names_of_unused_columns_are_not_taken_over() {
    let old = || string("old").with_column_name("name").with_required(false);
    let new = || string("new").with_column_name("NAME").with_required(false);

    for allow_drops in [false, true] {
        let refused = refusal(vec![old()], vec![new()], allow_drops);
        assert!(refused.contains("still belongs to 'item.old'"), "{refused}");
    }
}

#[test]
fn names_of_unused_tables_are_not_taken_over() {
    let before = snapshot(&schema([entity("old", "items", [])]));
    let after = schema([entity("new", "items", [])]);

    let refused = compare(&before, &after, true).unwrap().refused;
    assert!(refused[0].contains("still belongs to 'old'"), "{refused:?}");
}

/// Without a value for it, no row could be inserted any more.
#[test]
fn unused_columns_have_to_accept_null() {
    let refused = refusal(vec![string("a")], vec![], false);

    assert!(refused.contains("does not accept NULL"), "{refused}");
}

// -------------------- Accepted --------------------

#[test]
fn unused_tables_and_columns_stay() {
    // ----- Remove Them
    let mut with_plugin = base();
    with_plugin
        .require_entity_mut("user")
        .unwrap()
        .add_field(string("bio").with_required(false).with_unique(true))
        .unwrap();
    with_plugin
        .register_entity(entity("history", "history", [reference("user", "user")]))
        .unwrap();
    let before = snapshot(&with_plugin);
    let comparison = compare(&before, &base(), false).unwrap();

    assert!(comparison.changes.is_empty());
    assert_eq!(
        comparison.unused,
        [
            "column 'bio' of table 'users' (user.bio)",
            "table 'history' (history)"
        ]
    );

    // ----- Add Them Again
    let again = compare(&comparison.snapshot, &with_plugin, false).unwrap();
    assert!(again.changes.is_empty() && again.unused.is_empty());
}

#[test]
fn optional_fields_can_become_required() {
    let version = |required| schema([entity("a", "a", [string("a").with_required(required)])]);
    let before = snapshot(&version(false));

    let comparison = compare(&before, &version(true), false).unwrap();
    assert!(comparison.changes.is_empty() && comparison.refused.is_empty());
}

#[test]
fn wrong_schemas_are_errors() {
    let empty = Snapshot::empty(Dialect::Sqlite).unwrap();

    // ----- Reference to Nothing
    let missing = schema([entity("a", "a", [reference("b", "b")])]);
    assert!(matches!(
        compare(&empty, &missing, false),
        Err(MigrateError::Schema(_))
    ));

    // ----- Data Step With an Unknown Name
    let mut step = base();
    step.data_step("a", "UPDATE {nobody} SET a = 1").unwrap();
    assert!(matches!(
        compare(&empty, &step, false),
        Err(MigrateError::Template(_))
    ));

    // ----- Unknown Database
    assert!(matches!(
        Snapshot::empty(Dialect::Other),
        Err(MigrateError::UnsupportedDialect)
    ));
}

// -------------------- Snapshot --------------------

#[test]
fn snapshots_are_readable_json() {
    let notes = schema([
        entity("user", "users", []),
        entity(
            "note",
            "notes",
            [
                reference("author", "user").with_index(true),
                string("text").with_required(false),
            ],
        ),
    ]);
    let snapshot = snapshot(&notes);

    // ----- Round Trip
    let json = snapshot.to_json();
    assert_eq!(Snapshot::from_json(&json).unwrap(), snapshot);

    // ----- Format, Which Later Versions Have to Read
    let expected = include_str!("snapshot.json").replace("\r\n", "\n");
    assert_eq!(json, expected);
}

#[test]
fn other_formats_are_rejected() {
    for (json, reason) in [
        (r#"{"version": 2, "tables": []}"#, "it has version 2"),
        (r#"{"version": 1}"#, "missing field"),
        ("", "EOF"),
    ] {
        let error = Snapshot::from_json(json).unwrap_err().to_string();
        assert!(error.contains(reason), "{error}");
    }
}
