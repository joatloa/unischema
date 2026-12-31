//! One example of every kind of change.

use serde_json::{Value, json};
use unischema::{EntityDef, FieldDef, FieldType, OnDelete, Schema};

pub struct Case {
    pub name: &'static str,
    pub before: Schema,
    pub after: Schema,
    pub allow_drops: bool,
}

// -------------------- Schema --------------------

pub fn field(name: &str, field_type: FieldType) -> FieldDef {
    FieldDef::new(name, name, field_type)
}

pub fn string(name: &str) -> FieldDef {
    field(name, FieldType::String)
}

pub fn reference(name: &str, entity: &str) -> FieldDef {
    field(name, FieldType::Id).with_references(entity, OnDelete::Cascade)
}

/// An entity with an ID and the given fields.
pub fn entity(name: &str, table: &str, fields: impl IntoIterator<Item = FieldDef>) -> EntityDef {
    [field("id", FieldType::Id)]
        .into_iter()
        .chain(fields)
        .try_fold(EntityDef::new(name, table), EntityDef::with_field)
        .unwrap()
}

pub fn schema(entities: impl IntoIterator<Item = EntityDef>) -> Schema {
    let mut schema = Schema::new();
    schema.register_entities(entities).unwrap();
    schema
}

fn user() -> EntityDef {
    entity(
        "user",
        "users",
        [
            string("name").with_max_length(100),
            string("nick").with_max_length(100),
            string("email").with_required(false).with_unique(true),
        ],
    )
}

fn post() -> EntityDef {
    entity(
        "post",
        "posts",
        [
            reference("author", "user").with_index(true),
            string("title"),
            string("slug").with_max_length(50),
        ],
    )
}

/// Two tables, one of which references the other.
pub fn base() -> Schema {
    schema([user(), post()])
}

/// The same tables, with some fields changed or left out.
fn changed(change: impl Fn(&str, FieldDef) -> Option<FieldDef>) -> Schema {
    schema([user(), post()].map(|entity| {
        let name = entity.logical_name();
        let fields = entity.fields().iter().cloned();

        fields
            .filter_map(|field| change(&format!("{name}.{}", field.logical_name()), field))
            .try_fold(
                EntityDef::new(name, entity.table_name()),
                EntityDef::with_field,
            )
            .unwrap()
    }))
}

/// The base with something added to an entity.
fn extended(entity: &str, extend: impl FnOnce(&mut EntityDef)) -> Schema {
    let mut schema = base();
    extend(schema.require_entity_mut(entity).unwrap());
    schema
}

/// A required field of each type, with a default for existing rows.
pub fn defaults() -> [(FieldType, Value); 7] {
    [
        (FieldType::String, json!("it's \\ {a}")),
        (FieldType::Integer, json!(-5)),
        (FieldType::Float, json!(1.5)),
        (FieldType::Boolean, json!(true)),
        (
            FieldType::DateTime,
            json!("2026-01-02T03:04:05.123456+01:00"),
        ),
        (FieldType::Json, json!({"text": "it's \"\\\""})),
        (FieldType::Bytes, json!([0, 255])),
    ]
}

// -------------------- Cases --------------------

pub fn cases() -> Vec<Case> {
    let case = |name, before, after, allow_drops| Case {
        name,
        before,
        after,
        allow_drops,
    };
    let renamed = |table: &str| {
        let users = entity("user", table, user().fields()[1..].iter().cloned());
        schema([users, post()])
    };

    vec![
        case("create tables", schema([]), base(), false),
        // ----- Renames
        case("rename a table", base(), renamed("people"), false),
        case(
            "rename a table in case only",
            base(),
            renamed("Users"),
            false,
        ),
        case(
            "rename a column",
            base(),
            changed(|path, field| {
                Some(match path {
                    "user.id" => field.with_column_name("user_id"),
                    "user.email" => field.with_column_name("email_address"),
                    "post.author" => field.with_column_name("author_id"),
                    _ => field,
                })
            }),
            false,
        ),
        case(
            "swap two columns",
            base(),
            changed(|path, field| {
                Some(match path {
                    "user.name" => field.with_column_name("nick"),
                    "user.nick" => field.with_column_name("name"),
                    _ => field,
                })
            }),
            false,
        ),
        case(
            "swap two tables",
            base(),
            schema([
                entity("user", "posts", user().fields()[1..].iter().cloned()),
                entity("post", "users", post().fields()[1..].iter().cloned()),
            ]),
            false,
        ),
        case(
            "create a table with the old name of another",
            base(),
            {
                let mut schema = renamed("people");
                let email = string("email").with_unique(true);
                schema
                    .register_entity(entity("contact", "users", [email]))
                    .unwrap();
                schema
            },
            false,
        ),
        // ----- New Columns
        case(
            "add columns",
            base(),
            extended("user", |user| {
                user.add_field(string("bio").with_required(false)).unwrap();
                user.add_field(string("code").with_unique(true)).unwrap();
            }),
            false,
        ),
        case(
            "add columns with a default",
            base(),
            extended("user", |user| {
                for (field_type, default) in defaults() {
                    let name = format!("new{field_type:?}");
                    let field = field(&name, field_type).with_default_value(default);
                    user.add_field(field).unwrap();
                }
            }),
            false,
        ),
        case(
            "add columns with a reference",
            base(),
            extended("post", |post| {
                post.add_field(reference("editor", "user").with_index(true))
                    .unwrap();
                let parent = field("parent", FieldType::Id)
                    .with_references("post", OnDelete::SetNull)
                    .with_required(false);
                post.add_field(parent).unwrap();
                let owner = field("owner", FieldType::Id)
                    .with_references("user", OnDelete::Restrict)
                    .with_required(false);
                post.add_field(owner).unwrap();
            }),
            false,
        ),
        // ----- Indexes
        case(
            "create indexes",
            base(),
            extended("post", |post| {
                post.add_index(["author", "slug"], true).unwrap();
                post.add_index(["slug", "id"], false).unwrap();
            }),
            false,
        ),
        case(
            "drop an index",
            base(),
            changed(|path, field| {
                Some(match path {
                    "post.author" => field.with_index(false),
                    _ => field,
                })
            }),
            false,
        ),
        case(
            "make an index unique",
            base(),
            changed(|path, field| {
                Some(match path {
                    "post.author" => field.with_unique(true),
                    _ => field,
                })
            }),
            false,
        ),
        // ----- Data
        case(
            "move data",
            base(),
            {
                let mut schema = extended("user", |user| {
                    user.add_field(string("label").with_required(false))
                        .unwrap();
                });
                schema
                    .data_step("user/label", "UPDATE {user} SET {user.label} = {user.name}")
                    .unwrap();
                schema
            },
            false,
        ),
        // ----- Drops
        case(
            "drop columns",
            extended("post", |post| {
                post.add_index(["author", "slug"], true).unwrap();
            }),
            changed(|path, field| (!matches!(path, "user.email" | "post.author")).then_some(field)),
            true,
        ),
        case("drop a table", base(), schema([user()]), true),
    ]
}
