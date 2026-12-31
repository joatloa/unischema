//! How tables are described, and how values are checked.

#[path = "../auth_schema/mod.rs"]
mod auth_schema;
mod structure;

use std::sync::atomic::{AtomicI64, Ordering};

use serde_json::{Value, json};
use unischema::{
    EntityDef, FieldDef, FieldErrorKind, FieldType, Overrides, Owner, Schema, SchemaError,
};

fn field(name: &str, column: &str) -> FieldDef {
    FieldDef::new(name, column, FieldType::String)
}

fn user() -> EntityDef {
    EntityDef::new("user", "user")
        .with_field(field("id", "id"))
        .unwrap()
        .with_field(field("email_verified", "emailVerified"))
        .unwrap()
}

// -------------------- Entities --------------------

#[test]
fn entities_are_registered_and_found() {
    let mut schema = Schema::new();
    schema.register_entity(user()).unwrap();

    let entity = schema.entity("user").unwrap();
    assert_eq!(entity.table_name(), "user");
    assert_eq!(entity.column_name("email_verified"), Some("emailVerified"));
    assert!(schema.entity("missing").is_none());
}

#[test]
fn duplicate_entities_do_not_overwrite() {
    let mut schema = Schema::new();
    schema.register_entity(user()).unwrap();

    let replacement = EntityDef::new("user", "other_table");

    assert_eq!(
        schema.register_entity(replacement),
        Err(SchemaError::EntityAlreadyExists("user".into()))
    );

    assert_eq!(schema.entity("user").unwrap().table_name(), "user");
    assert_eq!(schema.entities().len(), 1);
}

#[test]
fn entities_cannot_share_a_table() {
    let mut schema = Schema::new();
    schema.register_entity(user()).unwrap();

    assert_eq!(
        schema.register_entity(EntityDef::new("profile", "user")),
        Err(SchemaError::TableConflict {
            table: "user".into(),
            existing_entity: "user".into(),
        })
    );

    assert!(schema.entity("profile").is_none());
}

#[test]
fn entities_can_have_the_same_columns() {
    let mut schema = Schema::new();
    schema.register_entity(user()).unwrap();

    let session = EntityDef::new("session", "session")
        .with_field(field("id", "id"))
        .unwrap();

    schema.register_entity(session).unwrap();
}

#[test]
fn entities_are_extended_and_added_later() {
    let mut schema = Schema::new();
    schema.register_entity(user()).unwrap();

    schema
        .require_entity_mut("user")
        .unwrap()
        .add_field(field("bio", "bio"))
        .unwrap();

    let profile = EntityDef::new("profile", "profile")
        .with_field(field("id", "id"))
        .unwrap();

    schema.register_entity(profile).unwrap();

    let user = schema.entity("user").unwrap();
    assert_eq!(user.column_name("bio"), Some("bio"));

    // Earlier fields are untouched.
    assert_eq!(user.column_name("id"), Some("id"));
    assert!(schema.entity("profile").is_some());
}

#[test]
fn missing_entities_are_errors() {
    let mut schema = Schema::new();

    assert_eq!(
        schema.require_entity_mut("user").err(),
        Some(SchemaError::EntityNotFound("user".into()))
    );

    assert_eq!(
        schema.require_entity("user").err(),
        Some(SchemaError::EntityNotFound("user".into()))
    );
}

#[test]
fn entities_are_registered_together_or_not_at_all() {
    let mut schema = Schema::new();
    let session = || EntityDef::new("session", "session");

    let duplicate = schema.register_entities([user(), session(), user()]);
    assert_eq!(
        duplicate,
        Err(SchemaError::EntityAlreadyExists("user".into()))
    );
    assert!(schema.entities().is_empty());

    schema.register_entities([user(), session()]).unwrap();
    assert_eq!(schema.entities().len(), 2);
}

// -------------------- Fields --------------------

#[test]
fn fields_cannot_share_a_name_or_column() {
    let mut entity = user();

    assert_eq!(
        entity.add_field(field("id", "other")),
        Err(SchemaError::FieldAlreadyExists {
            entity: "user".into(),
            field: "id".into(),
            existing_owner: Owner::default(),
            owner: Owner::default(),
        })
    );

    assert_eq!(
        entity.add_field(field("verified", "emailVerified")),
        Err(SchemaError::ColumnConflict {
            entity: "user".into(),
            column: "emailVerified".into(),
            existing_field: "email_verified".into(),
            existing_owner: Owner::default(),
            owner: Owner::default(),
        })
    );

    assert_eq!(entity.fields().len(), 2);
}

#[test]
fn columns_conflict_regardless_of_case() {
    assert!(matches!(
        user().add_field(field("verified", "EMAILVERIFIED")),
        Err(SchemaError::ColumnConflict { .. })
    ));
}

#[test]
fn fields_do_not_accept_input_by_default() {
    assert!(!field("role", "role").is_input());
}

#[test]
fn names_have_to_be_plain_identifiers() {
    let long = "a".repeat(64);

    for name in [
        "", "a.b", "a as b", "a\tb", "a\0b", "a\"b", "a`b", "a'b", &long,
    ] {
        assert!(
            matches!(
                user().add_field(field("extra", name)),
                Err(SchemaError::InvalidName { kind: "column", .. })
            ),
            "column {name:?}"
        );
        assert!(
            matches!(
                user().add_field(field(name, "extra")),
                Err(SchemaError::InvalidName { kind: "field", .. })
            ),
            "field {name:?}"
        );
        assert!(
            matches!(
                Schema::new().register_entity(EntityDef::new("user", name)),
                Err(SchemaError::InvalidName { kind: "table", .. })
            ),
            "table {name:?}"
        );
    }
}

#[test]
fn fields_describe_themselves() {
    // ----- Defaults
    let plain = field("role", "user_role");
    assert_eq!(plain.logical_name(), "role");
    assert_eq!(plain.column_name(), "user_role");
    assert_eq!(plain.field_type(), FieldType::String);
    assert_eq!(plain.owner(), &Owner::default());
    assert!(plain.is_required() && plain.is_returned());
    assert!(!plain.is_unique() && !plain.is_indexed() && !plain.has_default());
    assert_eq!(plain.default_value(), None);
    assert_eq!(plain.allowed_values(), None);

    // ----- Changed
    let role = plain
        .clone()
        .with_input(true)
        .with_unique(true)
        .with_default_value("user")
        .with_allowed_values(["user"]);
    assert!(role.is_input() && role.is_unique() && role.has_default());
    assert_eq!(role.fixed_default(), Some(&json!("user")));
    assert_eq!(role.default_value(), Some(json!("user")));
    assert_eq!(role.allowed_values().unwrap(), ["user"]);

    // ----- Indexes
    assert!(role.is_indexed(), "unique columns have an index");
    let indexed = plain.with_index(true);
    assert!(indexed.is_indexed() && !indexed.is_unique());
}

#[test]
fn fields_with_functions_equal_only_their_clones() {
    let validated = || field("a", "a").with_validator(Ok);
    let generated = || field("a", "a").with_generated_default(|| json!("a"));

    for (create, name) in [
        (&validated as &dyn Fn() -> FieldDef, "validator"),
        (&generated, "default"),
    ] {
        let field = create();
        assert_eq!(field, field.clone(), "{name}");
        assert_ne!(field, create(), "{name}");
        assert_ne!(field, self::field("a", "a"), "{name}");
    }

    // ----- Fixed Defaults
    let fixed = |value: &str| field("a", "a").with_default_value(value);
    assert_eq!(fixed("a"), fixed("a"));
    assert_ne!(fixed("a"), fixed("b"));
    assert_ne!(fixed("a"), generated());

    // ----- Inspection
    assert_eq!(generated().fixed_default(), None);
    assert!(format!("{:?}", validated()).contains("<function>"));
    assert!(format!("{:?}", fixed("standard")).contains("standard"));
}

// -------------------- Owners --------------------

#[test]
fn conflicts_name_both_sides() {
    // ----- Register an Application Field
    let mut schema = Schema::new();
    schema.set_registrant("Authr");
    schema.register_entity(user()).unwrap();
    schema
        .require_entity_mut("user")
        .unwrap()
        .add_field(field("bio", "bio").with_owner("the application"))
        .unwrap();

    // ----- Clash With It
    schema.set_registrant("plugin 'profile'");
    let user = schema.require_entity_mut("user").unwrap();
    let name_clash = user.add_field(field("bio", "biography")).unwrap_err();
    let column_clash = user.add_field(field("about", "bio")).unwrap_err();
    let core_clash = user.add_field(field("id", "other")).unwrap_err();

    // ----- Verify Messages
    for error in [name_clash.to_string(), column_clash.to_string()] {
        assert!(error.contains("plugin 'profile'"), "{error}");
        assert!(error.contains("the application"), "{error}");
    }
    assert!(core_clash.to_string().contains("Authr already"));

    let unnamed = self::user().add_field(field("id", "other")).unwrap_err();
    assert!(unnamed.to_string().contains("an unnamed owner already"));
}

#[test]
fn overrides_rename_and_hide_but_do_not_open_fields() {
    // ----- Apply Overrides
    let overrides = Overrides::new()
        .table_name("profile", "profiles")
        .column_name("profile", "bio", "biography")
        .hide("profile", "bio");
    let entity = EntityDef::new("profile", "profile")
        .with_field(field("id", "id"))
        .unwrap()
        .with_field(field("bio", "bio"))
        .unwrap();
    let entity = overrides.apply_entity(entity).unwrap();

    // ----- Verify Result
    let bio = entity.field("bio").unwrap();
    assert_eq!(entity.table_name(), "profiles");
    assert_eq!(bio.column_name(), "biography");
    assert!(!bio.is_returned());
    assert!(!bio.is_input());
    assert_eq!(entity.field("id"), Some(&field("id", "id")));

    // ----- Report Typos
    let mut schema = Schema::new();
    schema.register_entity(entity).unwrap();
    assert!(overrides.check(&schema).is_ok());
    assert_eq!(
        overrides.hide("profile", "boi").check(&schema),
        Err(SchemaError::FieldNotFound {
            entity: "profile".into(),
            field: "boi".into(),
        })
    );
    let missing = || Err(SchemaError::EntityNotFound("profil".into()));
    let table = Overrides::new().table_name("profil", "profiles");
    assert_eq!(table.check(&schema), missing());
    let column = Overrides::new().column_name("profil", "bio", "biography");
    assert_eq!(column.check(&schema), missing());
}

// -------------------- Values --------------------

fn typed(field_type: FieldType) -> FieldDef {
    FieldDef::new("extra", "extra", field_type)
}

#[test]
fn values_are_checked_against_the_type() {
    for (field_type, valid, invalid) in [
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
        assert_eq!(typed(field_type).check(valid.clone()), Ok(valid));
        assert!(typed(field_type).check(invalid).is_err(), "{field_type:?}");
    }

    let any = json!({"nested": [1, null]});
    assert_eq!(typed(FieldType::Json).check(any.clone()), Ok(any));
}

#[test]
fn values_are_null_only_if_optional() {
    assert!(typed(FieldType::String).check(Value::Null).is_err());
    assert!(
        typed(FieldType::String)
            .with_required(false)
            .check(Value::Null)
            .is_ok()
    );
}

#[test]
fn values_are_limited_validated_and_normalized() {
    // ----- Allowed Values
    let role = typed(FieldType::String).with_allowed_values(["user", "admin"]);
    assert!(role.check(json!("admin")).is_ok());
    let error = role.check(json!("root")).unwrap_err();
    assert_eq!(error.code(), "FIELD_INVALID");
    assert_eq!(
        error.to_string(),
        "Field 'extra' must be one of: user, admin"
    );

    // ----- Validator
    let name = typed(FieldType::String).with_validator(|value| {
        let text = value.as_str().unwrap_or_default().trim().to_lowercase();
        if text.is_empty() {
            Err("must not be empty".to_owned())
        } else {
            Ok(text.into())
        }
    });
    assert_eq!(name.check(json!(" Ada ")), Ok(json!("ada")));
    assert_eq!(
        name.check(json!("  ")).unwrap_err().kind,
        FieldErrorKind::Invalid("must not be empty".into())
    );
}

/// A validator can change a value, but not turn it into one that the column
/// does not accept.
#[test]
fn validated_values_are_checked_again() {
    let becomes = |value: Value| {
        typed(FieldType::String).with_validator(move |_| Ok::<_, String>(value.clone()))
    };

    assert!(becomes(json!(1)).check(json!("a")).is_err());
    assert!(becomes(Value::Null).check(json!("a")).is_err());
    let optional = becomes(Value::Null).with_required(false);
    assert_eq!(optional.check(json!("a")), Ok(Value::Null));
}

#[test]
fn definitions_reject_defaults_of_the_wrong_type() {
    assert!(
        typed(FieldType::Integer)
            .with_default_value("1")
            .check_definition()
            .is_err()
    );
    assert!(
        typed(FieldType::Integer)
            .with_default_value(1)
            .check_definition()
            .is_ok()
    );
    assert!(
        typed(FieldType::Integer)
            .with_allowed_values(["1"])
            .check_definition()
            .is_err()
    );
}

#[test]
fn generated_defaults_are_computed_for_each_record() {
    let next = AtomicI64::new(0);
    let field = typed(FieldType::Integer)
        .with_generated_default(move || next.fetch_add(1, Ordering::Relaxed).into());

    assert_eq!(field.default_value(), Some(json!(0)));
    assert_eq!(field.default_value(), Some(json!(1)));
    assert_eq!(field, field.clone());
    assert!(format!("{field:?}").contains("<generated>"));
}
