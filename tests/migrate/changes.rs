//! Every kind of change, on tables with rows.

use serde_json::Value as Json;
use unidatabase::{DatabaseError, ExecuteSql, Value};
use unischema::{FieldDef, Schema};

use crate::{
    cases::{base, cases, defaults, entity, field, schema, string},
    common::{
        TestPool, create,
        dump::{assert_same, dump},
        fetch, migrate, on_every_database, run,
    },
};

on_every_database!(
    changes_keep_rows_and_can_be_undone,
    existing_rows_get_defaults,
    data_is_moved,
    required_columns_reject_null,
);

// -------------------- Rows --------------------

/// Two users and their posts, for the fields that every case has.
async fn insert_rows<P: TestPool>(pool: &P, schema: &Schema) {
    if schema.entity("user").is_none() {
        return;
    }

    for sql in [
        "INSERT INTO {user} ({user.id}, {user.name}, {user.nick}) VALUES \
         ('u1', 'Ada', 'countess'), ('u2', 'Grace', 'admiral')",
        "INSERT INTO {post} ({post.id}, {post.author}, {post.title}, {post.slug}) VALUES \
         ('p1', 'u1', 'Notes', 'notes'), ('p2', 'u2', 'Compilers', 'compilers')",
    ] {
        run_template(pool, schema, sql).await.unwrap();
    }
}

async fn run_template<P: TestPool>(
    mut pool: &P,
    schema: &Schema,
    sql: &str,
) -> Result<u64, P::Error> {
    let sql = unischema::migrate::render_template(sql, P::DIALECT, schema).unwrap();
    pool.execute_sql(sql.as_str()).await
}

/// The rows of `schema`, reduced to what `other` has too.
async fn shared_rows<P: TestPool>(
    pool: &P,
    schema: &Schema,
    other: &Schema,
) -> Vec<Vec<Vec<Value>>> {
    let mut rows = Vec::new();
    for entity in schema.entities() {
        let name = entity.logical_name();
        let Some(other) = other.entity(name) else {
            continue;
        };
        let columns: Vec<_> = entity
            .fields()
            .iter()
            .map(FieldDef::logical_name)
            .filter(|field| other.has_field(field))
            .map(|field| format!("{{{name}.{field}}}"))
            .collect();
        let columns = columns.join(", ");
        let sql = format!("SELECT {columns} FROM {{{name}}} ORDER BY {{{name}.id}}");
        rows.push(fetch(pool, schema, &sql).await);
    }
    rows
}

/// Whether the database still enforces the reference of a post to its user.
async fn assert_reference_works<P: TestPool>(pool: &P, schema: &Schema, context: &str) {
    let author = schema.entity("post").and_then(|post| post.field("author"));
    if author.is_none() {
        return;
    }

    // ----- Reject Missing Users
    let sql = "INSERT INTO {post} ({post.id}, {post.author}, {post.title}, {post.slug}) \
               VALUES ('p3', 'nobody', 'a', 'a')";
    let error = run_template(pool, schema, sql).await.unwrap_err();
    assert_eq!(
        error.constraint(),
        Some(unidatabase::ConstraintKind::ForeignKey),
        "{context}: {error}"
    );

    // ----- Delete Posts Together With Their User
    run_template(pool, schema, "DELETE FROM {user} WHERE {user.id} = 'u1'")
        .await
        .unwrap();
    let posts = fetch(pool, schema, "SELECT {post.id} FROM {post}").await;
    assert_eq!(posts, [[Value::Text("p2".into())]], "{context}");
}

// -------------------- Tests --------------------

async fn changes_keep_rows_and_can_be_undone<P: TestPool>(new_pool: impl AsyncFn() -> P) {
    for case in cases() {
        // ----- Prepare
        let pool = new_pool().await;
        let before = create(&pool, &case.before).await;
        insert_rows(&pool, &case.before).await;
        let original = dump(&pool).await;
        let original_rows = shared_rows(&pool, &case.before, &case.after).await;

        // ----- Apply
        let (script, _) = migrate(&before, &case.after, case.allow_drops);
        run(&pool, &script.up).await;

        // ----- Compare With New Tables
        let expected = new_pool().await;
        create(&expected, &case.after).await;
        assert_same(&dump(&pool).await, &dump(&expected).await, case.name);
        let rows = shared_rows(&pool, &case.after, &case.before).await;
        assert_eq!(sorted(rows), sorted(original_rows.clone()), "{}", case.name);

        // ----- Undo
        run(&pool, &script.down).await;
        assert_same(&dump(&pool).await, &original, case.name);
        if !case.allow_drops {
            let rows = shared_rows(&pool, &case.before, &case.after).await;
            assert_eq!(rows, original_rows, "{}", case.name);
            if case.before.entity("post").is_some() {
                assert_reference_works(&pool, &case.before, case.name).await;
            }
        }
    }
}

/// Entities can be registered in another order.
fn sorted(mut tables: Vec<Vec<Vec<Value>>>) -> Vec<String> {
    let mut tables: Vec<_> = tables.drain(..).map(|rows| format!("{rows:?}")).collect();
    tables.sort();
    tables
}

/// The default in the file has to be stored like a value that is bound later.
async fn existing_rows_get_defaults<P: TestPool>(new_pool: impl AsyncFn() -> P) {
    // ----- A Table With a Row
    let pool = new_pool().await;
    let before = schema([entity("item", "items", [])]);
    let snapshot = create(&pool, &before).await;
    run_template(
        &pool,
        &before,
        "INSERT INTO {item} ({item.id}) VALUES ('a')",
    )
    .await
    .unwrap();

    // ----- Add a Field of Each Type
    let mut after = before.clone();
    let item = after.require_entity_mut("item").unwrap();
    for (position, (field_type, default)) in defaults().into_iter().enumerate() {
        let field = field(&format!("f{position}"), field_type).with_default_value(default);
        item.add_field(field).unwrap();
    }
    let (script, _) = migrate(&snapshot, &after, false);
    run(&pool, &script.up).await;

    // ----- Read It
    let sql = "SELECT {item.f0}, {item.f1}, {item.f2}, {item.f3}, {item.f4}, {item.f5}, {item.f6} \
               FROM {item}";
    let rows = fetch(&pool, &after, sql).await;
    let [text, integer, float, boolean, time, json, bytes] = &rows[0][..] else {
        panic!("{rows:?}");
    };
    assert_eq!(text, &Value::Text("it's \\ {a}".into()));
    assert_eq!(integer, &Value::Int(-5));
    assert_eq!(float, &Value::Float(1.5));
    assert!(
        matches!(boolean, Value::Bool(true) | Value::Int(1)),
        "{boolean:?}"
    );
    assert_eq!(bytes, &Value::Bytes(vec![0, 255]));

    // In UTC, although the default has an offset.
    let (Value::Timestamp(time) | Value::Text(time)) = time else {
        panic!("{time:?}");
    };
    assert_eq!(time, "2026-01-02 02:04:05.123456");

    let (Value::Json(json) | Value::Text(json)) = json else {
        panic!("{json:?}");
    };
    let json: Json = serde_json::from_str(json).unwrap();
    assert_eq!(json, serde_json::json!({"text": "it's \"\\\""}));
}

async fn data_is_moved<P: TestPool>(new_pool: impl AsyncFn() -> P) {
    let case = cases().into_iter().find(|case| case.name == "move data");
    let case = case.unwrap();

    // ----- An Existing Database Gets the Step Once
    let pool = new_pool().await;
    let before = create(&pool, &case.before).await;
    insert_rows(&pool, &case.before).await;
    let (script, after) = migrate(&before, &case.after, false);
    run(&pool, &script.up).await;
    let labels = fetch(
        &pool,
        &case.after,
        "SELECT {user.label} FROM {user} ORDER BY {user.id}",
    )
    .await;
    assert_eq!(
        labels,
        [[Value::Text("Ada".into())], [Value::Text("Grace".into())]]
    );
    assert_eq!(migrate(&after, &case.after, false).0.up, "");

    // ----- A New One Does Not
    let empty = unischema::migrate::Snapshot::empty(P::DIALECT).unwrap();
    let (script, snapshot) = migrate(&empty, &case.after, false);
    assert!(!script.up.contains("Move data"));
    assert_eq!(snapshot, {
        let (_, snapshot) = migrate(&snapshot, &case.after, false);
        snapshot
    });
}

/// `NOT NULL` belongs to new tables, but not to new columns.
async fn required_columns_reject_null<P: TestPool>(new_pool: impl AsyncFn() -> P) {
    let pool = new_pool().await;
    let before = base();
    let snapshot = create(&pool, &before).await;

    // ----- New Table
    let missing = "INSERT INTO {user} ({user.id}, {user.nick}) VALUES ('u1', 'a')";
    let error = run_template(&pool, &before, missing).await.unwrap_err();
    assert!(error.to_string().contains("name"), "{error}");

    // ----- New Column
    let mut after = before;
    let user = after.require_entity_mut("user").unwrap();
    user.add_field(string("bio")).unwrap();
    let (script, _) = migrate(&snapshot, &after, false);
    run(&pool, &script.up).await;
    insert_rows(&pool, &after).await;
}
