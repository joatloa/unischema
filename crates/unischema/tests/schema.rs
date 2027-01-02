//! Describing tables, and checking values.

use serde_json::{Value, json};
use unischema::{
    EntityDef, FieldDef, FieldErrorKind, FieldType, IndexDef, OnDelete, Overrides, Schema,
    SchemaError,
};

fn field(name: &str, field_type: FieldType) -> FieldDef {
    FieldDef::new(name, name, field_type)
}

fn string(name: &str) -> FieldDef {
    field(name, FieldType::String)
}

fn reference(name: &str, entity: &str) -> FieldDef {
    field(name, FieldType::Id).with_references(entity, OnDelete::Cascade)
}

/// An entity with an ID and more fields.
fn entity(name: &str, fields: impl IntoIterator<Item = FieldDef>) -> EntityDef {
    let mut entity = EntityDef::new(name, name);
    entity.add_field(field("id", FieldType::Id)).unwrap();
    for field in fields {
        entity.add_field(field).unwrap();
    }
    entity
}

fn schema(entities: impl IntoIterator<Item = EntityDef>) -> Schema {
    let mut schema = Schema::new();
    schema.register_entities(entities).unwrap();
    schema
}

/// Asserts that an error contains a text.
#[track_caller]
fn assert_error<T, E: ToString>(result: Result<T, E>, text: &str) {
    let error = result.err().expect("should fail").to_string();
    assert!(error.contains(text), "{error}");
}

// -------------------- Registry --------------------

#[test]
fn names_and_tables_are_unique() {
    let mut schema = schema([entity("user", [])]);

    assert_error(
        schema.register_entity(EntityDef::new("user", "other")),
        "entity 'user' is already registered",
    );
    assert_error(
        schema.register_entity(EntityDef::new("other", "USER")),
        "already used by entity 'user'",
    );
    assert_error(schema.require_entity("missing"), "'missing' is not");
}

#[test]
fn entities_are_registered_together_or_not_at_all() {
    let mut schema = Schema::new();
    let result = schema.register_entities([entity("a", []), entity("b", []), entity("a", [])]);

    assert!(result.is_err());
    assert!(schema.entities().is_empty());
}

#[test]
fn conflicts_between_fields_name_both_owners() {
    let mut schema = Schema::new();
    schema.set_registrant("the application");
    schema.register_entity(entity("user", [])).unwrap();
    schema.set_registrant("plugin 'profile'");
    let user = schema.require_entity_mut("user").unwrap();
    user.add_field(string("bio")).unwrap();

    // ----- Same Name
    assert_error(
        user.add_field(string("id")),
        "plugin 'profile' cannot add field 'id' to entity 'user': the application already",
    );

    // ----- Same Column, Regardless of Case
    let field = FieldDef::new("about", "BIO", FieldType::String).with_owner("someone");
    assert_error(
        user.add_field(field),
        "someone cannot use column 'BIO' of entity 'user': plugin 'profile' already",
    );
}

#[test]
fn names_have_to_be_plain_identifiers() {
    for name in ["", "a.b", "a as b", "a\"b", "a`b", "a'b", &"a".repeat(64)] {
        assert_error(entity("user", []).with_field(string(name)), "invalid field");
        assert_error(
            Schema::new().register_entity(EntityDef::new("user", name)),
            "invalid table",
        );
    }
}

#[test]
fn reserved_names_apply_to_later_fields() {
    let user = entity("user", []).with_reserved_names(["id", "password"]);

    assert_error(user.with_field(string("Password")), "the name is reserved");
}

#[test]
fn fields_are_additional_after_the_registration() {
    let mut schema = schema([entity("user", [string("name")])]);
    let user = schema.require_entity_mut("user").unwrap();
    assert!(user.additional_fields().is_empty());

    user.add_field(string("bio")).unwrap();
    assert_eq!(user.additional_fields(), [string("bio")]);
}

#[test]
fn data_steps_are_unique() {
    let mut schema = Schema::new();
    schema.data_step("a", "SELECT 1").unwrap();

    assert_error(schema.data_step("a", "SELECT 2"), "already registered");
}

// -------------------- Overrides --------------------

#[test]
fn overrides_rename_and_hide() {
    let overrides = Overrides::new()
        .table_name("user", "people")
        .column_name("user", "bio", "biography")
        .hide("user", "bio");
    let user = overrides
        .apply_entity(entity("user", [string("bio")]))
        .unwrap();

    assert_eq!(user.table_name(), "people");
    assert_eq!(user.column_name("bio"), Some("biography"));
    assert!(!user.field("bio").unwrap().is_returned());

    // ----- Typos
    let schema = schema([user]);
    assert_eq!(overrides.check(&schema), Ok(()));
    assert_error(overrides.hide("user", "boi").check(&schema), "'boi'");
    assert_error(
        Overrides::new().table_name("usr", "x").check(&schema),
        "'usr'",
    );
}

// -------------------- References --------------------

#[test]
fn entities_are_ordered_by_their_references() {
    let schema = schema([
        entity("comment", [reference("note", "note")]),
        // An entity can reference itself.
        entity(
            "note",
            [reference("author", "user"), reference("parent", "note")],
        ),
        entity("user", []),
    ]);

    let order = schema.creation_order().unwrap();
    let names: Vec<_> = order.iter().map(|entity| entity.logical_name()).collect();
    assert_eq!(names, ["user", "note", "comment"]);
}

#[test]
fn impossible_references_are_rejected() {
    let circle = schema([
        entity("a", [reference("b", "b")]),
        entity("b", [reference("a", "a")]),
    ]);
    assert_error(circle.check(), "in a circle: 'a' -> 'b' -> 'a'");

    let missing = schema([entity("a", [reference("b", "b")])]);
    assert_error(missing.check(), "'b', which is not registered");

    let without_id = schema([entity("a", [reference("b", "b")]), EntityDef::new("b", "b")]);
    assert_error(without_id.check(), "'b', which has no ID");
}

// -------------------- Columns --------------------

#[test]
fn an_entity_has_one_id() {
    let user = entity("user", [reference("manager", "user")]);
    assert_eq!(user.id_field(), Some(&field("id", FieldType::Id)));

    assert_error(user.with_field(field("other", FieldType::Id)), "second ID");
}

#[test]
fn indexes_are_combined() {
    let index = |fields: &[&str], unique| {
        let mut index = EntityDef::new("a", "a");
        for name in fields {
            index.add_field(string(name)).unwrap();
        }
        index.add_index(fields.iter().copied(), unique).unwrap();
        index.indexes().remove(0)
    };
    let note = entity("note", [string("a").with_index(true), string("b")])
        .with_unique_index(["a", "b"])
        .unwrap()
        // The unique one does the same and more.
        .with_index(["a", "b"])
        .unwrap();

    let expected: [IndexDef; 2] = [index(&["a"], false), index(&["a", "b"], true)];
    assert_eq!(note.indexes(), expected);
    // MySQL cannot index a string without a limit.
    assert_eq!(note.field("b").unwrap().max_length(), Some(255));
}

#[test]
fn impossible_indexes_are_rejected() {
    let file = entity(
        "file",
        [
            string("path").with_max_length(700),
            string("name"),
            field("content", FieldType::Bytes),
        ],
    );

    for (fields, reason) in [
        (vec![], "has no fields"),
        (vec!["name", "name"], "names a field twice"),
        (vec!["content"], "JSON or bytes"),
        (vec!["path", "name"], "too long for MySQL"),
        (vec!["missing"], "no field named 'missing'"),
    ] {
        assert_error(file.clone().with_index(fields), reason);
    }
}

#[test]
fn impossible_definitions_are_rejected() {
    let set_null = field("a", FieldType::Id).with_references("a", OnDelete::SetNull);
    assert_eq!(
        set_null.clone().with_required(false).check_definition(),
        Ok(())
    );

    for (field, reason) in [
        (set_null, "cannot be required"),
        (
            field("a", FieldType::Id).with_required(false),
            "cannot be optional",
        ),
        (
            string("a").with_references("a", OnDelete::Cascade),
            "has to be `Id`",
        ),
        (
            field("a", FieldType::Integer).with_max_length(1),
            "not a string",
        ),
        (string("a").with_max_length(0), "between 1 and 16383"),
        (
            string("a").with_max_length(769).with_index(true),
            "up to 768",
        ),
        (
            field("a", FieldType::Json).with_unique(true),
            "cannot do for JSON",
        ),
        (
            field("a", FieldType::Integer).with_allowed_values(["1"]),
            "not a string",
        ),
        (
            field("a", FieldType::Integer).with_default_value("1"),
            "default that is not accepted",
        ),
    ] {
        assert_error(field.check_definition(), reason);
    }
}

// -------------------- Values --------------------

#[test]
fn values_have_the_type_of_the_field() {
    for (field_type, valid, invalid) in [
        (FieldType::Id, json!("a"), json!("a".repeat(37))),
        (FieldType::String, json!("a"), json!(1)),
        (FieldType::Integer, json!(-1), json!(1.5)),
        (FieldType::Float, json!(1), json!("1")),
        (FieldType::Boolean, json!(true), json!(1)),
        (
            FieldType::DateTime,
            json!("2026-01-02T03:04:05Z"),
            json!("2026-01-02"),
        ),
        (FieldType::Bytes, json!([0, 255]), json!([256])),
    ] {
        let field = field("a", field_type);
        assert_eq!(field.check(valid.clone()), Ok(valid));
        assert!(field.check(invalid).is_err(), "{field_type:?}");
        assert!(field.check(Value::Null).is_err(), "{field_type:?}");
        assert!(field.with_required(false).check(Value::Null).is_ok());
    }
}

#[test]
fn values_are_limited() {
    let length = string("a").with_max_length(2);
    assert!(length.check(json!("äö")).is_ok(), "counts characters");
    assert_error(length.check(json!("abc")), "longer than 2 characters");

    let allowed = string("a").with_allowed_values(["x", "y"]);
    assert!(allowed.check(json!("y")).is_ok());
    assert_error(allowed.check(json!("z")), "must be one of: x, y");
}

#[test]
fn validators_can_change_values() {
    let trimmed = string("a").with_validator(|value| match value.as_str().map(str::trim) {
        None | Some("") => Err("must not be empty".to_owned()),
        Some(text) => Ok(text.into()),
    });
    assert_eq!(trimmed.check(json!(" a ")), Ok(json!("a")));
    let error = trimmed.check(json!(" ")).unwrap_err();
    assert_eq!(
        error.kind,
        FieldErrorKind::Invalid("must not be empty".into())
    );

    // ----- But Not Into Something That the Column Does Not Accept
    for result in [json!(1), Value::Null] {
        let field = string("a").with_validator(move |_| Ok(result.clone()));
        assert!(field.check(json!("a")).is_err());
    }
}

#[test]
fn defaults_are_fixed_or_generated() {
    let fixed = string("a").with_default_value("x");
    assert_eq!(fixed.default_value(), Some(json!("x")));
    assert_eq!(fixed.fixed_default(), Some(&json!("x")));

    let generated = string("a").with_generated_default(|| json!("y"));
    assert_eq!(generated.default_value(), Some(json!("y")));
    assert_eq!(generated.fixed_default(), None);

    assert_eq!(string("a").default_value(), None);
    assert_eq!(
        SchemaError::EntityNotFound("a".into()).to_string(),
        "entity 'a' is not registered"
    );
}
