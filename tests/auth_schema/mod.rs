//! A copy of Authr's tables, so that Unischema is built against what it has to
//! support in the end.
//!
//! `*.sql` are the scripts with which Authr creates the same tables today, for
//! comparison.

// Not every test target uses all of it.
#![allow(dead_code)]

use serde_json::json;
use unischema::{EntityDef, FieldDef, FieldType, OnDelete, Overrides, Schema, SchemaError};

/// The entities, in the order in which Authr registers them.
pub const ENTITIES: [&str; 4] = ["user", "session", "account", "verification"];

/// Keys that requests and responses use next to the fields of a user.
const USER_KEYS: [&str; 6] = [
    "emailVerified",
    "createdAt",
    "updatedAt",
    "password",
    "rememberMe",
    "callbackURL",
];

// -------------------- Fields --------------------

fn field(name: &str, column: &str, field_type: FieldType) -> FieldDef {
    FieldDef::new(name, column, field_type)
}

fn string(name: &str, column: &str) -> FieldDef {
    field(name, column, FieldType::String)
}

fn time(name: &str, column: &str) -> FieldDef {
    field(name, column, FieldType::DateTime)
}

fn user_id() -> FieldDef {
    field("user_id", "userId", FieldType::Id)
        .with_references("user", OnDelete::Cascade)
        .with_index(true)
}

fn entity(name: &str, fields: Vec<FieldDef>) -> Result<EntityDef, SchemaError> {
    let id = field("id", "id", FieldType::Id);
    let timestamps = [
        time("created_at", "createdAt"),
        time("updated_at", "updatedAt"),
    ];

    [id].into_iter()
        .chain(fields)
        .chain(timestamps)
        .try_fold(EntityDef::new(name, name), EntityDef::with_field)
}

// -------------------- Authr --------------------

/// The four tables, with the names that `overrides` choose.
pub fn auth_schema(overrides: &Overrides) -> Schema {
    build(overrides).unwrap()
}

fn build(overrides: &Overrides) -> Result<Schema, SchemaError> {
    // ----- User
    let user = entity(
        "user",
        vec![
            string("name", "name").with_max_length(255),
            string("email", "email")
                .with_required(false)
                .with_unique(true),
            field("email_verified", "emailVerified", FieldType::Boolean),
            string("image", "image").with_required(false),
        ],
    )?
    .with_reserved_names(USER_KEYS);

    // ----- Session
    let session = entity(
        "session",
        vec![
            user_id(),
            string("token_hash", "tokenHash").with_unique(true),
            time("expires_at", "expiresAt").with_index(true),
            field("lifetime", "lifetime", FieldType::Integer),
            string("ip_address", "ipAddress").with_required(false),
            string("user_agent", "userAgent").with_required(false),
        ],
    )?;

    // ----- Account
    let account = entity(
        "account",
        vec![
            user_id(),
            string("account_id", "accountId"),
            string("provider_id", "providerId"),
            string("access_token", "accessToken").with_required(false),
            string("refresh_token", "refreshToken").with_required(false),
            time("access_token_expires_at", "accessTokenExpiresAt").with_required(false),
            time("refresh_token_expires_at", "refreshTokenExpiresAt").with_required(false),
            time("refresh_locked_until", "refreshLockedUntil").with_required(false),
            string("scope", "scope").with_required(false),
            string("id_token", "idToken").with_required(false),
            string("password_hash", "passwordHash").with_required(false),
        ],
    )?
    .with_unique_index(["provider_id", "account_id"])?;

    // ----- Verification
    let verification = entity(
        "verification",
        vec![
            string("identifier", "identifier").with_index(true),
            string("value", "value"),
            user_id().with_required(false),
            string("purpose", "purpose").with_max_length(255),
            time("expires_at", "expiresAt").with_index(true),
        ],
    )?;

    // ----- Register
    let mut schema = Schema::new();
    schema.set_registrant("Authr");
    for entity in [user, session, account, verification] {
        schema.register_entity(overrides.apply_entity(entity)?)?;
    }
    schema.check()?;

    Ok(schema)
}

/// Gives every table and column another name than by default.
pub fn renamed() -> Overrides {
    let schema = auth_schema(&Overrides::new());

    schema
        .entities()
        .iter()
        .fold(Overrides::new(), |overrides, entity| {
            let name = entity.logical_name();
            let overrides = overrides.table_name(name, format!("app_{name}s"));

            entity.fields().iter().fold(overrides, |overrides, field| {
                let field = field.logical_name();
                overrides.column_name(name, field, format!("x_{field}"))
            })
        })
}

// -------------------- Application and Plugin --------------------

/// Adds fields as an application does in Authr's configuration.
pub fn add_application_fields(schema: &mut Schema) {
    schema.set_registrant("the application");
    let user = schema.require_entity_mut("user").unwrap();
    user.add_field(string("role", "role").with_default_value("user"))
        .unwrap();
    user.add_field(string("locale", "preferred_locale").with_required(false))
        .unwrap();
}

/// Adds a field and a table as a plugin does.
pub fn add_plugin(schema: &mut Schema) {
    schema.set_registrant("plugin 'display-name'");
    schema
        .require_entity_mut("user")
        .unwrap()
        .add_field(string("displayName", "displayName").with_required(false))
        .unwrap();

    let history = entity(
        "nameHistory",
        vec![
            user_id(),
            string("name", "name"),
            field("details", "details", FieldType::Json).with_default_value(json!({})),
        ],
    )
    .unwrap();
    schema.register_entity(history).unwrap();
}
