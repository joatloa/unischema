//! One example of every kind of change.

use serde_json::json;
use unischema::{EntityDef, FieldDef, FieldType, OnDelete, Schema};

/// A change to [`base`].
pub struct Case {
    pub name: &'static str,
    pub after: Schema,
}

pub fn string(name: &str) -> FieldDef {
    FieldDef::new(name, name, FieldType::String)
}

pub fn reference(name: &str, entity: &str) -> FieldDef {
    FieldDef::new(name, name, FieldType::Id).with_references(entity, OnDelete::Cascade)
}

/// An entity with an ID and the given fields.
pub fn entity(name: &str, table: &str, fields: impl IntoIterator<Item = FieldDef>) -> EntityDef {
    let id = FieldDef::new("id", "id", FieldType::Id);

    [id].into_iter()
        .chain(fields)
        .try_fold(EntityDef::new(name, table), EntityDef::with_field)
        .unwrap()
}

pub fn schema(entities: impl IntoIterator<Item = EntityDef>) -> Schema {
    let mut schema = Schema::new();
    schema.register_entities(entities).unwrap();
    schema
}

fn author_fields() -> Vec<FieldDef> {
    vec![
        string("name").with_max_length(50),
        string("nick").with_max_length(50),
        string("email").with_required(false).with_unique(true),
    ]
}

fn note_fields() -> Vec<FieldDef> {
    vec![
        reference("author", "author").with_index(true),
        string("title"),
        string("slug").with_max_length(50).with_required(false),
    ]
}

/// Authors and their notes.
pub fn base() -> Schema {
    schema([
        entity("author", "authors", author_fields()),
        entity("note", "notes", note_fields()),
    ])
}

/// The base with other fields.
fn with_fields(change: impl Fn(FieldDef) -> Option<FieldDef>) -> Schema {
    let change = |fields: Vec<FieldDef>| fields.into_iter().filter_map(&change);

    schema([
        entity("author", "authors", change(author_fields())),
        entity("note", "notes", change(note_fields())),
    ])
}

/// The base with more fields or indexes for notes.
fn extended(extend: impl FnOnce(&mut EntityDef)) -> Schema {
    let mut schema = base();
    extend(schema.require_entity_mut("note").unwrap());
    schema
}

pub fn cases() -> Vec<Case> {
    let case = |name, after| Case { name, after };
    let replace = |name: &'static str, change: fn(FieldDef) -> FieldDef| {
        with_fields(move |field| {
            Some(if field.logical_name() == name {
                change(field)
            } else {
                field
            })
        })
    };

    vec![
        // ----- Renames
        case(
            "rename a table, and use its name again",
            schema([
                entity("author", "people", author_fields()),
                entity("note", "notes", note_fields()),
                entity("company", "authors", [string("email").with_unique(true)]),
            ]),
        ),
        case(
            "rename a column",
            replace("author", |field| field.with_column_name("author_id")),
        ),
        case(
            "swap two columns",
            with_fields(|field| {
                Some(match field.logical_name() {
                    "name" => field.with_column_name("nick"),
                    "nick" => field.with_column_name("name"),
                    _ => field,
                })
            }),
        ),
        // ----- New Columns
        case(
            "add columns",
            extended(|note| {
                let done = FieldDef::new("done", "done", FieldType::Boolean);
                note.add_field(done.with_default_value(false)).unwrap();
                note.add_field(string("code").with_unique(true)).unwrap();
            }),
        ),
        case(
            "add a reference",
            extended(|note| {
                let parent = FieldDef::new("parent", "parent", FieldType::Id)
                    .with_references("note", OnDelete::SetNull)
                    .with_required(false);
                note.add_field(parent).unwrap();
            }),
        ),
        // ----- Indexes
        case(
            "create an index",
            extended(|note| note.add_index(["author", "slug"], true).unwrap()),
        ),
        case(
            "drop an index",
            replace("author", |field| field.with_index(false)),
        ),
        // ----- Data
        case("move data", {
            let mut schema = extended(|note| {
                let label = FieldDef::new("label", "label", FieldType::Json);
                let label = label.with_default_value(json!({"text": "it's"}));
                note.add_field(label).unwrap();
            });
            let step = "UPDATE {note} SET {note.slug} = {note.title}";
            schema.data_step("fill-slugs", step).unwrap();
            schema
        }),
        // ----- Drops
        case(
            "drop columns",
            with_fields(|field| {
                (!["author", "email"].contains(&field.logical_name())).then_some(field)
            }),
        ),
        case(
            "drop a table",
            schema([entity("author", "authors", author_fields())]),
        ),
    ]
}
