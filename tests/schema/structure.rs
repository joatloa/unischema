//! What the database has to know about fields: IDs, lengths, references and
//! indexes.

use serde_json::json;
use unischema::{
    EntityDef, FieldDef, FieldType, IndexDef, OnDelete, Overrides, Schema, SchemaError,
};

use crate::auth_schema::{self, auth_schema};

fn id() -> FieldDef {
    FieldDef::new("id", "id", FieldType::Id)
}

fn reference(name: &str, entity: &str) -> FieldDef {
    FieldDef::new(name, name, FieldType::Id).with_references(entity, OnDelete::Cascade)
}

fn string(name: &str) -> FieldDef {
    FieldDef::new(name, name, FieldType::String)
}

/// Registers entities with an ID and the given fields.
fn schema<const N: usize>(entities: [(&str, Vec<FieldDef>); N]) -> Schema {
    let mut schema = Schema::new();
    for (name, fields) in entities {
        let entity = [id()]
            .into_iter()
            .chain(fields)
            .try_fold(EntityDef::new(name, name), EntityDef::with_field)
            .unwrap();
        schema.register_entity(entity).unwrap();
    }
    schema
}

fn index(fields: &[&str], unique: bool) -> (Vec<String>, bool) {
    (fields.iter().map(|&field| field.into()).collect(), unique)
}

fn indexes(entity: &EntityDef) -> Vec<(Vec<String>, bool)> {
    let parts = |index: IndexDef| (index.fields, index.unique);

    entity.indexes().into_iter().map(parts).collect()
}

// -------------------- IDs and Lengths --------------------

#[test]
fn entities_have_one_id() {
    // ----- References Are Not the ID
    let session = EntityDef::new("session", "session")
        .with_field(reference("userId", "user"))
        .unwrap();
    assert!(session.id_field().is_none());

    // ----- A Second ID Is Rejected
    let mut session = session.with_field(id()).unwrap();
    assert_eq!(session.id_field(), Some(&id()));
    let error = session
        .add_field(FieldDef::new("other", "other", FieldType::Id))
        .unwrap_err();
    assert!(
        error.to_string().contains("a second ID, next to 'id'"),
        "{error}"
    );
}

#[test]
fn lengths_are_checked_in_characters() {
    // ----- Explicit
    let name = string("name").with_max_length(3);
    assert!(name.check(json!("äöü")).is_ok());
    assert_eq!(
        name.check(json!("abcd")).unwrap_err().to_string(),
        "Field 'name' must not be longer than 3 characters"
    );

    // ----- Implied
    assert_eq!(id().max_length(), Some(36));
    assert_eq!(string("name").max_length(), None);
    assert_eq!(string("name").with_index(true).max_length(), Some(255));
    assert!(id().check(json!("a".repeat(37))).is_err());
}

// -------------------- Indexes --------------------

#[test]
fn indexes_cover_several_fields() {
    let account = EntityDef::new("account", "account")
        .with_field(string("provider"))
        .unwrap()
        .with_field(string("account"))
        .unwrap()
        .with_field(string("scope").with_index(true))
        .unwrap()
        .with_unique_index(["provider", "account"])
        .unwrap()
        // Does nothing more than the unique one.
        .with_index(["provider", "account"])
        .unwrap();

    assert_eq!(
        indexes(&account),
        [
            index(&["scope"], false),
            index(&["provider", "account"], true)
        ]
    );
    assert_eq!(account.field("provider").unwrap().max_length(), Some(255));
}

#[test]
fn impossible_indexes_are_rejected() {
    let entity = EntityDef::new("file", "file")
        .with_field(string("path").with_max_length(700))
        .unwrap()
        .with_field(string("name"))
        .unwrap()
        .with_field(FieldDef::new("content", "content", FieldType::Bytes))
        .unwrap();

    for (fields, reason) in [
        (vec![], "has no fields"),
        (vec!["name", "name"], "names a field twice"),
        (vec!["name", "content"], "contains JSON or bytes"),
        (vec!["path", "name"], "is too long for MySQL"),
        (vec!["nmae"], "has no field named 'nmae'"),
    ] {
        let error = entity.clone().with_index(fields).unwrap_err();
        assert!(error.to_string().contains(reason), "{error}");
    }
}

// -------------------- Definitions --------------------

#[test]
fn columns_that_cannot_exist_are_rejected() {
    let set_null = |required| {
        FieldDef::new("user", "user", FieldType::Id)
            .with_references("user", OnDelete::SetNull)
            .with_required(required)
    };

    for valid in [
        id(),
        set_null(false),
        string("a").with_max_length(16_383),
        string("a").with_max_length(768).with_unique(true),
    ] {
        assert_eq!(valid.check_definition(), Ok(()));
    }
    for (invalid, reason) in [
        (set_null(true), "cannot be required"),
        (id().with_required(false), "cannot be optional"),
        (id().with_max_length(10), "not a string"),
        (string("a").with_max_length(0), "between 1 and 16383"),
        (
            string("a").with_max_length(769).with_index(true),
            "up to 768 characters",
        ),
        (
            string("a").with_references("user", OnDelete::Cascade),
            "has to be `Id`",
        ),
        (
            FieldDef::new("a", "a", FieldType::Json).with_index(true),
            "cannot do for JSON",
        ),
        (
            string("a").with_max_length(1).with_default_value("ab"),
            "a default that is not accepted",
        ),
    ] {
        let error = invalid.check_definition().unwrap_err();
        assert!(error.contains(reason), "{error}");
    }
}

#[test]
fn reserved_names_apply_to_later_fields() {
    let mut user = EntityDef::new("user", "user")
        .with_field(id())
        .unwrap()
        .with_reserved_names(["id", "callbackURL"]);

    let error = user.add_field(string("callbackUrl")).unwrap_err();
    assert!(
        matches!(&error, SchemaError::ReservedName { field, .. } if field == "callbackUrl"),
        "{error}"
    );

    // ----- Overrides Keep Them
    let overrides = Overrides::new().column_name("user", "id", "user_id");
    let mut user = overrides.apply_entity(user).unwrap();
    assert_eq!(user.column_name("id"), Some("user_id"));
    assert!(user.add_field(string("callbackUrl")).is_err());
}

// -------------------- References --------------------

#[test]
fn entities_are_ordered_by_their_references() {
    let schema = schema([
        ("comment", vec![reference("post", "post")]),
        ("tag", vec![]),
        // An entity can reference itself.
        (
            "post",
            vec![reference("author", "user"), reference("parent", "post")],
        ),
        ("user", vec![]),
    ]);

    schema.check().unwrap();
    let order: Vec<_> = schema
        .creation_order()
        .unwrap()
        .iter()
        .map(|entity| entity.logical_name())
        .collect();
    assert_eq!(order, ["user", "post", "comment", "tag"]);
}

#[test]
fn circles_are_rejected() {
    let schema = schema([
        ("start", vec![reference("a", "a")]),
        ("a", vec![reference("b", "b")]),
        ("b", vec![reference("a", "a")]),
    ]);

    assert_eq!(
        schema.check(),
        Err(SchemaError::CircularReference(
            ["a", "b", "a"].map(str::to_owned).to_vec()
        ))
    );
}

#[test]
fn references_need_an_entity_with_an_id() {
    // ----- Missing Entity
    let missing = schema([("session", vec![reference("user", "user")])]);
    let error = missing.check().unwrap_err().to_string();
    assert!(error.contains("'user', which is not registered"), "{error}");

    // ----- Missing ID
    let mut without_id = missing;
    without_id
        .register_entity(EntityDef::new("user", "user"))
        .unwrap();
    let error = without_id.check().unwrap_err().to_string();
    assert!(error.contains("'user', which has no ID"), "{error}");
}

// -------------------- Data Steps --------------------

#[test]
fn data_steps_have_unique_names() {
    let mut schema = Schema::new();
    schema.data_step("a", "UPDATE {user} SET x = 1").unwrap();

    assert_eq!(
        schema.data_step("a", "SELECT 1"),
        Err(SchemaError::DataStepAlreadyExists("a".into()))
    );
    assert_eq!(schema.data_steps().len(), 1);
}

// -------------------- Authr --------------------

#[test]
fn the_tables_of_authr_can_be_described() {
    let mut schema = auth_schema(&auth_schema::renamed());
    auth_schema::add_application_fields(&mut schema);
    auth_schema::add_plugin(&mut schema);
    schema.check().unwrap();

    // ----- Names
    let account = schema.entity("account").unwrap();
    assert_eq!(account.table_name(), "app_accounts");
    assert_eq!(account.column_name("user_id"), Some("x_user_id"));

    // ----- What Only the SQL Said Before
    assert_eq!(account.id_field().unwrap().column_name(), "x_id");
    assert_eq!(
        account.field("user_id").unwrap().references().unwrap(),
        schema
            .entity("session")
            .unwrap()
            .field("user_id")
            .unwrap()
            .references()
            .unwrap()
    );
    assert_eq!(
        indexes(account),
        [
            index(&["user_id"], false),
            index(&["provider_id", "account_id"], true)
        ]
    );
    let purpose = schema.entity("verification").unwrap().field("purpose");
    assert_eq!(purpose.unwrap().max_length(), Some(255));

    // ----- Reserved Names
    let user = schema.require_entity_mut("user").unwrap();
    assert!(user.add_field(string("password")).is_err());
}

// -------------------- Additional Fields --------------------

#[test]
fn fields_are_additional_after_the_entity_was_registered() {
    let names = |entity: &EntityDef| -> Vec<String> {
        let fields = entity.additional_fields().iter();
        fields
            .map(|field| field.logical_name().to_owned())
            .collect()
    };

    // ----- Before
    let user = EntityDef::new("user", "user").with_field(id()).unwrap();
    assert!(names(&user).is_empty());

    // ----- After
    let mut schema = Schema::new();
    schema.register_entity(user).unwrap();
    let user = schema.require_entity_mut("user").unwrap();
    assert!(names(user).is_empty());
    user.add_field(string("bio")).unwrap();
    assert_eq!(names(user), ["bio"]);
}
