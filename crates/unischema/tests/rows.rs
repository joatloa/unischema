//! Reading and writing rows on every database.

#[path = "common/mod.rs"]
mod common;

use std::error::Error;

use chrono::{DateTime, Duration, SubsecRound, Utc};
use common::{TestPool, on_every_database};
use serde_json::{Value, json};
use unidatabase::{DynamicRow, ExecuteSearch, Searchable};
use uniquery::col;
use unischema::{
    AdditionalFields, FieldDef, FieldType, Overrides, Schema,
    migrate::{Snapshot, compare, create_tables},
    rows::{Cipher, CipherContext, Entity, Field, Filter, RowError, Stored, Table, transaction},
};
use uuid::Uuid;

on_every_database!(
    every_type_is_read_as_it_was_written,
    additional_fields_are_checked_and_stored,
    filters_select_rows,
    updates_change_single_fields,
    save_writes_the_whole_row,
    save_changes_only_writes_what_differs,
    updates_can_change_several_rows,
    joined_rows_are_split,
    columns_without_a_field_can_be_used,
    violated_constraints_are_named,
    encrypted_fields_need_their_row,
    transactions_lock_and_roll_back,
    renamed_tables_and_columns_work,
);

// -------------------- Entities --------------------

#[derive(Entity, Clone, Debug, PartialEq)]
#[entity(table = "authors")]
struct Author {
    #[field(id)]
    id: Uuid,
    #[field(unique)]
    name: String,
    born: Option<i64>,
}

fn author(name: &str, born: Option<i64>) -> Author {
    Author {
        id: Uuid::new_v4(),
        name: name.to_owned(),
        born,
    }
}

#[derive(Clone, Debug, PartialEq)]
enum Status {
    Draft,
    Published,
}

impl Stored for Status {
    type As = String;
}

impl From<Status> for String {
    fn from(status: Status) -> Self {
        format!("{status:?}")
    }
}

impl TryFrom<String> for Status {
    type Error = String;

    fn try_from(text: String) -> Result<Self, String> {
        match text.as_str() {
            "Draft" => Ok(Self::Draft),
            "Published" => Ok(Self::Published),
            other => Err(format!("unknown status '{other}'")),
        }
    }
}

#[derive(Entity, Clone, Debug, PartialEq)]
#[entity(table = "notes", unique(author, title))]
struct Note {
    #[field(id)]
    id: Uuid,
    #[field(references = "author", on_delete = "cascade", index)]
    author: Uuid,
    #[field(max_length = 50)]
    title: String,
    status: Status,
    #[field(created_at)]
    created_at: DateTime<Utc>,
    #[field(updated_at)]
    updated_at: DateTime<Utc>,
    #[field(additional)]
    more: AdditionalFields,
}

fn note(author: &Author, title: &str) -> Note {
    Note {
        id: Uuid::new_v4(),
        author: author.id,
        title: title.to_owned(),
        status: Status::Draft,
        created_at: DateTime::default(),
        updated_at: DateTime::default(),
        more: AdditionalFields::new(),
    }
}

fn schema() -> Schema {
    let mut schema = Schema::new();
    schema.register::<Author>().unwrap();
    schema.register::<Note>().unwrap();
    schema
}

/// Creates the tables, and an author.
async fn setup<P: TestPool>(pool: &P, schema: &Schema) -> (Table<Author>, Table<Note>, Author) {
    create_tables(pool, schema).await.unwrap();
    let authors = Table::new(schema).unwrap();
    let mut ada = author("Ada", Some(1815));
    authors.insert(&mut &*pool, &mut ada).await.unwrap();

    (authors, Table::new(schema).unwrap(), ada)
}

// -------------------- Types --------------------

#[derive(Entity, Clone, Debug, PartialEq)]
struct Everything {
    #[field(id)]
    id: String,
    truth: bool,
    small: i32,
    unsigned: u32,
    large: i64,
    float: f64,
    time: DateTime<Utc>,
    json: Value,
    bytes: Vec<u8>,
    #[field(column = "other")]
    renamed: Option<Status>,
    #[field(skip)]
    skipped: u8,
}

async fn every_type_is_read_as_it_was_written<P: TestPool>(pool: P) {
    let mut schema = Schema::new();
    schema.register::<Everything>().unwrap();
    create_tables(&pool, &schema).await.unwrap();
    let table = Table::<Everything>::new(&schema).unwrap();

    for (id, renamed) in [("a", Some(Status::Published)), ("b", None)] {
        let mut row = Everything {
            id: id.to_owned(),
            truth: true,
            small: i32::MIN,
            unsigned: u32::MAX,
            large: i64::MAX,
            float: 1.5,
            time: Utc::now().trunc_subsecs(6),
            json: json!({"a": [1, null, "it's"]}),
            bytes: vec![0, 255],
            renamed,
            skipped: 1,
        };
        table.insert(&mut &pool, &mut row).await.unwrap();

        row.skipped = 0;
        let found = table.find_one(&mut &pool, Everything::ID.eq(id)).await;
        assert_eq!(found.unwrap(), Some(row));
    }
}

// -------------------- Additional Fields --------------------

async fn additional_fields_are_checked_and_stored<P: TestPool>(pool: P) {
    // ----- A Row That Is Older Than the Fields
    let mut schema = schema();
    let (_, notes, ada) = setup(&pool, &schema).await;
    let mut old = note(&ada, "old");
    notes.insert(&mut &pool, &mut old).await.unwrap();
    let empty = Snapshot::empty(P::DIALECT).unwrap();
    let before = compare(&empty, &schema, false).unwrap().snapshot;

    let entity = schema.require_entity_mut("note").unwrap();
    let defaults = [
        ("text", FieldType::String, json!("it's \\ {a}")),
        ("integer", FieldType::Integer, json!(-5)),
        ("float", FieldType::Float, json!(1.5)),
        ("boolean", FieldType::Boolean, json!(true)),
        (
            "time",
            FieldType::DateTime,
            json!("2026-01-02T03:04:05.123456Z"),
        ),
        ("json", FieldType::Json, json!({"a": "\"\\"})),
        ("bytes", FieldType::Bytes, json!([0, 255])),
    ];
    for (name, field_type, default) in defaults.clone() {
        let field = FieldDef::new(name, format!("x_{name}"), field_type);
        entity.add_field(field.with_default_value(default)).unwrap();
    }
    let trimmed = FieldDef::new("trimmed", "trimmed", FieldType::String)
        .with_required(false)
        .with_validator(|value| Ok(value.as_str().unwrap_or_default().trim().into()));
    entity.add_field(trimmed).unwrap();
    let change = compare(&before, &schema, false).unwrap();
    pool.run_script(&change.script().unwrap().up).await;

    // ----- Both Get the Defaults
    let notes = Table::<Note>::new(&schema).unwrap();
    let mut new = note(&ada, "new");
    new.more.insert("trimmed".to_owned(), json!(" a "));
    notes.insert(&mut &pool, &mut new).await.unwrap();
    for (id, trimmed) in [(old.id, Value::Null), (new.id, json!("a"))] {
        let found = notes.find_one(&mut &pool, Note::ID.eq(id)).await.unwrap();
        let more = found.unwrap().more;
        for (name, _, default) in &defaults {
            assert_eq!(&more[*name], default);
        }
        assert_eq!(more["trimmed"], trimmed);
    }

    // ----- Wrong Values
    for (name, value, code) in [
        ("integer", json!("1"), "FIELD_INVALID"),
        ("integer", Value::Null, "FIELD_INVALID"),
        ("other", json!(1), "FIELD_UNKNOWN"),
    ] {
        let fields = AdditionalFields::from_iter([(name.to_owned(), value)]);
        let mut row = note(&ada, "wrong");
        row.more = fields.clone();
        let insert = notes.insert(&mut &pool, &mut row).await.map(|()| true);
        let update = notes.update(new.id).additional(fields);
        for result in [insert, update.execute(&mut &pool).await] {
            assert!(matches!(result, Err(RowError::Field(error)) if error.code() == code));
        }
    }
}

/// Nobody can supply a value for a field that the struct cannot hold.
#[tokio::test]
async fn structs_without_additional_fields_use_the_defaults() {
    for (default, is_ok) in [(Some("x"), true), (None, false)] {
        let mut schema = schema();
        let mut field = FieldDef::new("extra", "extra", FieldType::String);
        if let Some(default) = default {
            field = field.with_default_value(default);
        }
        let entity = schema.require_entity_mut("author").unwrap();
        entity.add_field(field).unwrap();

        let pool = common::pools::sqlx_sqlite().await;
        create_tables(&pool, &schema).await.unwrap();
        let authors = Table::<Author>::new(&schema).unwrap();
        let result = authors.insert(&mut &pool, &mut author("Ada", None)).await;
        assert_eq!(result.is_ok(), is_ok);
    }
}

// -------------------- Queries --------------------

async fn filters_select_rows<P: TestPool>(pool: P) {
    let (authors, ..) = setup(&pool, &schema()).await;
    for (name, born) in [("Bob", Some(1900)), ("Cid", None)] {
        let mut row = author(name, born);
        authors.insert(&mut &pool, &mut row).await.unwrap();
    }
    let (name, born) = (Author::NAME, Author::BORN);

    // ----- Filters
    for (filter, expected) in [
        (Filter::all(), "Ada Bob Cid"),
        (name.eq("Ada"), "Ada"),
        (name.ne("Ada"), "Bob Cid"),
        // `NULL` is a value like any other.
        (born.eq(None), "Cid"),
        (born.ne(None), "Ada Bob"),
        (born.ne(1900), "Ada Cid"),
        (born.lt(1900), "Ada"),
        (born.lte(1900), "Ada Bob"),
        (born.gt(1815), "Bob"),
        (born.gte(1815), "Ada Bob"),
        (name.is_in(["Ada", "Cid"]), "Ada Cid"),
        (name.is_in(Vec::<String>::new()), ""),
        (name.eq("Ada").or(name.eq("Bob")).and(born.gt(1850)), "Bob"),
    ] {
        let found = authors.find(&mut &pool, filter).await.unwrap();
        let mut names: Vec<_> = found.into_iter().map(|author| author.name).collect();
        names.sort();
        assert_eq!(names.join(" "), expected);
    }

    // ----- By Hand
    let query = authors
        .select()
        .order_by(col(authors.column(name)).desc())
        .limit(1);
    let last = authors.fetch(&mut &pool, query).await.unwrap();
    assert_eq!(last[0].name, "Cid");

    // ----- Delete
    let deleted = authors.delete(&mut &pool, born.ne(None)).await.unwrap();
    assert_eq!(deleted, 2);
    let left = authors.find(&mut &pool, Filter::all()).await.unwrap();
    assert_eq!(left.len(), 1);
}

async fn updates_change_single_fields<P: TestPool>(pool: P) {
    let (_, notes, ada) = setup(&pool, &schema()).await;
    let mut row = note(&ada, "a");
    notes.insert(&mut &pool, &mut row).await.unwrap();
    assert_eq!(row.created_at, row.updated_at);
    assert!(Utc::now() - row.created_at < Duration::minutes(1));
    let mut db = &pool;

    // ----- One Field, and the Timestamp
    let update = notes.update(row.id).set(Note::STATUS, Status::Published);
    assert!(update.execute(&mut db).await.unwrap());
    let found = notes.find_one(&mut db, Note::ID.eq(row.id)).await.unwrap();
    let found = found.unwrap();
    assert_eq!(found.status, Status::Published);
    assert_eq!(
        (&found.title, found.created_at),
        (&row.title, row.created_at)
    );
    assert!(found.updated_at > row.updated_at);

    // ----- Conditions
    for (title, is_updated) in [("b", false), ("a", true)] {
        let update = notes
            .update(row.id)
            .set(Note::TITLE, "c")
            .only_if(Note::TITLE.eq(title));
        assert_eq!(update.execute(&mut db).await.unwrap(), is_updated);
    }

    // ----- Nothing to Do
    assert!(!notes.update(row.id).execute(&mut db).await.unwrap());
    let missing = notes.update(Uuid::nil()).set(Note::TITLE, "d");
    assert!(!missing.execute(&mut db).await.unwrap());
}

async fn save_writes_the_whole_row<P: TestPool>(pool: P) {
    let (authors, notes, ada) = setup(&pool, &schema()).await;
    let mut row = note(&ada, "a");
    notes.insert(&mut &pool, &mut row).await.unwrap();
    let created_at = row.created_at;

    row.title = "b".to_owned();
    assert!(notes.save(&mut &pool, &mut row).await.unwrap());
    assert_eq!(row.created_at, created_at);
    let found = notes.find(&mut &pool, Filter::all()).await.unwrap();
    assert_eq!(found, [row]);

    // ----- The Row Exists, Even if Nothing Changes
    assert!(authors.save(&mut &pool, &mut ada.clone()).await.unwrap());
    let mut missing = author("Bob", None);
    assert!(!authors.save(&mut &pool, &mut missing).await.unwrap());
}

async fn save_changes_only_writes_what_differs<P: TestPool>(pool: P) {
    // ----- A Row That Breaks Today's Rules
    let mut schema = schema();
    let place = FieldDef::new("place", "place", FieldType::String);
    let entity = schema.require_entity_mut("note").unwrap();
    entity.add_field(place).unwrap();
    let (_, notes, ada) = setup(&pool, &schema).await;
    let mut row = note(&ada, "a");
    row.more.insert("place".to_owned(), json!("here"));
    notes.insert(&mut &pool, &mut row).await.unwrap();
    pool.run_script("ALTER TABLE notes ADD COLUMN size VARCHAR(9)")
        .await;
    let entity = schema.require_entity_mut("note").unwrap();
    let size = FieldDef::new("size", "size", FieldType::String);
    entity.add_field(size).unwrap();
    let notes = Table::<Note>::new(&schema).unwrap();
    let mut db = &pool;
    let find = Note::ID.eq(row.id);
    let mut row = notes.find_one(&mut db, find).await.unwrap().unwrap();
    assert_eq!(row.more["size"], Value::Null);

    // ----- Every Field Is Checked, or Only the Changed Ones
    let result = notes.save(&mut db, &mut row.clone()).await;
    assert!(matches!(result, Err(RowError::Field(_))));
    let before = row.clone();
    row.title = "b".to_owned();
    // Somebody else changes another field.
    let update = notes.update(row.id).set(Note::STATUS, Status::Published);
    update.execute(&mut db).await.unwrap();
    let is_saved = notes.save_changes(&mut db, before, &mut row).await;
    assert!(is_saved.unwrap());
    let found = notes.find(&mut db, Filter::all()).await.unwrap();
    assert_eq!(
        (&found[0].title, &found[0].status),
        (&row.title, &Status::Published)
    );

    let before = row.clone();
    row.more.insert("size".to_owned(), json!(1));
    let result = notes.save_changes(&mut db, before, &mut row).await;
    assert!(matches!(result, Err(RowError::Field(_))));
}

async fn updates_can_change_several_rows<P: TestPool>(pool: P) {
    let (authors, notes, ada) = setup(&pool, &schema()).await;
    for title in ["a", "b", "c"] {
        let mut row = note(&ada, title);
        notes.insert(&mut &pool, &mut row).await.unwrap();
    }

    let update = notes
        .update_where(Note::TITLE.ne("c"))
        .set(Note::STATUS, Status::Published);
    assert!(update.execute(&mut &pool).await.unwrap());
    let drafts = notes.find(&mut &pool, Note::STATUS.eq(Status::Draft)).await;
    assert_eq!(drafts.unwrap().len(), 1);

    let update = authors.update_where(Author::NAME.eq("Bob"));
    let update = update.set(Author::BORN, 1);
    assert!(!update.execute(&mut &pool).await.unwrap());
}

/// Both tables have a column `id`.
async fn joined_rows_are_split<P: TestPool>(pool: P) {
    let (authors, notes, ada) = setup(&pool, &schema()).await;
    let mut row = note(&ada, "a");
    notes.insert(&mut &pool, &mut row).await.unwrap();

    let query = authors
        .columns()
        .iter()
        .fold(notes.select(), |query, column| {
            query.select(column.as_str())
        })
        .inner_join("authors", col("authors.id").eq(col("notes.author")));
    let mut rows: Vec<DynamicRow> = query.execute(&mut &pool).await.unwrap();
    let (note, rest) = notes.split(rows.remove(0)).unwrap();
    let (author, _) = authors.split(rest).unwrap();
    assert_eq!((note, author), (row, ada));
}

async fn columns_without_a_field_can_be_used<P: TestPool>(pool: P) {
    const LOCKED: Field<Author, Option<i64>> = Field::new("locked");
    let locked = FieldDef::new("locked", "locked", FieldType::Integer).with_required(false);
    let mut schema = Schema::new();
    let entity = Author::describe().unwrap().with_field(locked);
    schema.register_entity(entity.unwrap()).unwrap();
    create_tables(&pool, &schema).await.unwrap();
    let authors = Table::<Author>::new(&schema).unwrap();
    let mut ada = author("Ada", None);
    authors.insert(&mut &pool, &mut ada).await.unwrap();

    for is_first in [true, false] {
        let update = authors.update(ada.id).set(LOCKED, 1);
        let update = update.only_if(LOCKED.eq(None));
        assert_eq!(update.execute(&mut &pool).await.unwrap(), is_first);
    }
}

// -------------------- Constraints --------------------

async fn violated_constraints_are_named<P: TestPool>(pool: P) {
    let (authors, notes, ada) = setup(&pool, &schema()).await;

    // ----- One Field
    let result = authors.insert(&mut &pool, &mut author("Ada", None)).await;
    assert!(
        matches!(result, Err(RowError::Conflict { field: Some(field), .. }) if field == "name")
    );

    // ----- Several Fields
    notes
        .insert(&mut &pool, &mut note(&ada, "a"))
        .await
        .unwrap();
    let result = notes.insert(&mut &pool, &mut note(&ada, "a")).await;
    assert!(matches!(
        result,
        Err(RowError::Conflict { field: None, .. })
    ));

    // ----- Reference
    let result = notes
        .insert(&mut &pool, &mut note(&author("Bob", None), "b"))
        .await;
    assert!(matches!(result, Err(RowError::Reference)));

    // ----- Deleted Together
    authors.delete(&mut &pool, Filter::all()).await.unwrap();
    let left = notes.find(&mut &pool, Filter::all()).await.unwrap();
    assert!(left.is_empty());
}

// -------------------- Encryption --------------------

#[derive(Entity, Clone, Debug, PartialEq)]
#[entity(table = "secrets")]
struct Secret {
    #[field(id)]
    id: String,
    #[field(encrypted)]
    value: String,
    #[field(encrypted)]
    hint: Option<String>,
}

/// Not a cipher at all, but it knows where a value belongs.
struct Label;

fn label(context: &CipherContext<'_>) -> String {
    format!("{}.{}.{}:", context.entity, context.field, context.row_id)
}

impl Cipher for Label {
    fn encrypt(
        &self,
        value: &str,
        context: &CipherContext<'_>,
    ) -> Result<String, Box<dyn Error + Send + Sync>> {
        Ok(label(context) + value)
    }

    fn decrypt(
        &self,
        encrypted: &str,
        context: &CipherContext<'_>,
    ) -> Result<String, Box<dyn Error + Send + Sync>> {
        let value = encrypted.strip_prefix(&label(context));
        Ok(value.ok_or("belongs to another row")?.to_owned())
    }
}

async fn encrypted_fields_need_their_row<P: TestPool>(pool: P) {
    let mut schema = Schema::new();
    schema.register::<Secret>().unwrap();
    create_tables(&pool, &schema).await.unwrap();
    let secrets = Table::<Secret>::with_cipher(&schema, Label).unwrap();
    let mut db = &pool;

    // ----- Insert and Update
    let mut secret = Secret {
        id: "1".to_owned(),
        value: "a".to_owned(),
        hint: None,
    };
    secrets.insert(&mut db, &mut secret).await.unwrap();
    let update = secrets.update("1").set(Secret::VALUE, "b");
    update.execute(&mut db).await.unwrap();
    secret.value = "b".to_owned();
    let found = secrets.find(&mut db, Filter::all()).await.unwrap();
    assert_eq!(found, [secret]);

    let update = secrets.update_where(Filter::all()).set(Secret::VALUE, "c");
    assert!(update.execute(&mut db).await.is_err());

    // ----- What Is Stored
    let sql = "SELECT value, hint FROM secrets";
    let stored: (String, Option<String>) = db.execute_search_one(sql).await.unwrap();
    assert_eq!(stored, ("secret.value.1:b".to_owned(), None));

    // ----- Moved to Another Row
    pool.run_script("UPDATE secrets SET id = '2'").await;
    let result = secrets.find(&mut db, Filter::all()).await;
    assert!(matches!(result, Err(RowError::Cipher { field, .. }) if field == "value"));
}

// -------------------- Transactions and Names --------------------

async fn transactions_lock_and_roll_back<P: TestPool>(pool: P) {
    let (authors, _, ada) = setup(&pool, &schema()).await;

    #[derive(Debug)]
    enum Failure {
        Refused,
        Row(RowError),
    }
    impl From<RowError> for Failure {
        fn from(error: RowError) -> Self {
            Self::Row(error)
        }
    }

    // ----- Every Error Rolls Back
    for is_refused in [true, false] {
        let table = authors.clone();
        let result: Result<(), Failure> = transaction(&mut &pool, async move |tx| {
            let mut locked = table.lock(tx, Author::ID.eq(ada.id)).await?;
            locked[0].name = "Bob".to_owned();
            table.save(tx, &mut locked[0]).await?;
            if is_refused {
                return Err(Failure::Refused);
            }
            // The name is taken now.
            Ok(table.insert(tx, &mut author("Bob", None)).await?)
        })
        .await;
        match result.unwrap_err() {
            Failure::Refused => assert!(is_refused),
            Failure::Row(error) => assert!(matches!(error, RowError::Conflict { .. })),
        }
    }

    let found = authors.find(&mut &pool, Filter::all()).await.unwrap();
    assert_eq!(found[0].name, "Ada");
}

async fn renamed_tables_and_columns_work<P: TestPool>(pool: P) {
    let overrides = Overrides::new()
        .table_name("author", "people")
        .column_name("author", "id", "key")
        .column_name("author", "name", "full name".replace(' ', "_"));
    let mut schema = Schema::new();
    let entity = overrides.apply_entity(Author::describe().unwrap());
    schema.register_entity(entity.unwrap()).unwrap();
    create_tables(&pool, &schema).await.unwrap();

    let authors = Table::<Author>::new(&schema).unwrap();
    assert_eq!(authors.column(Author::NAME), "full_name");
    let mut ada = author("Ada", None);
    authors.insert(&mut &pool, &mut ada).await.unwrap();
    let update = authors.update(ada.id).set(Author::NAME, "Eve");
    assert!(update.execute(&mut &pool).await.unwrap());
    let result = authors.insert(&mut &pool, &mut author("Eve", None)).await;
    assert!(
        matches!(result, Err(RowError::Conflict { field: Some(field), .. }) if field == "name")
    );
    let deleted = authors.delete(&mut &pool, Author::NAME.eq("Eve")).await;
    assert_eq!(deleted.unwrap(), 1);
}

#[test]
fn tables_need_an_entity_with_every_field() {
    assert!(Table::<Author>::new(&Schema::new()).is_err());

    let mut schema = Schema::new();
    let other = unischema::EntityDef::new("author", "authors");
    schema.register_entity(other).unwrap();
    assert!(Table::<Author>::new(&schema).is_err());
}
