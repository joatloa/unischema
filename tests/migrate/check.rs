//! The check at startup, and creating tables without files.

use unischema::{
    FieldType, Overrides, Schema,
    migrate::{Dialect, MigrateError, check, create_tables},
};

use crate::{
    auth_schema::{add_plugin, auth_schema, renamed},
    cases::{entity, field, reference, schema, string},
    common::{TestPool, dump::dump, on_every_database, run},
};

on_every_database!(
    problems_are_listed,
    equivalent_tables_are_accepted,
    tables_are_created_once,
    instances_can_start_together,
);

async fn problems<P: TestPool>(pool: &P, schema: &Schema) -> Vec<String> {
    match check(pool, schema).await {
        Err(MigrateError::Mismatch(problems)) => problems,
        other => panic!("{other:?}"),
    }
}

// -------------------- Check --------------------

async fn problems_are_listed<P: TestPool>(new_pool: impl AsyncFn() -> P) {
    let pool = new_pool().await;
    let expected = schema([
        entity("user", "users", []),
        entity(
            "post",
            "posts",
            [
                reference("author", "user"),
                reference("editor", "user"),
                string("title").with_required(false),
                string("slug").with_unique(true),
                field("views", FieldType::Integer).with_index(true),
                string("text"),
            ],
        ),
        entity("tag", "tags", []),
    ]);

    // ----- Tables That Almost Fit
    let quote = if P::DIALECT == Dialect::MySql {
        "`"
    } else {
        "\""
    };
    run(
        &pool,
        &"CREATE TABLE 'users' ('id' VARCHAR(36) PRIMARY KEY NOT NULL);
          CREATE TABLE 'posts' (
              'id' VARCHAR(36) PRIMARY KEY NOT NULL,
              'author' VARCHAR(36) NOT NULL,
              'editor' VARCHAR(36) NOT NULL,
              'title' VARCHAR(255) NOT NULL,
              'slug' VARCHAR(255) NOT NULL,
              'views' BIGINT NOT NULL,
              FOREIGN KEY ('editor') REFERENCES 'users' ('id') ON DELETE RESTRICT
          );
          CREATE INDEX 'slug_index' ON 'posts' ('slug');
          CREATE INDEX 'views_index' ON 'posts' ('slug', 'views');"
            .replace('\'', quote),
    )
    .await;

    // ----- Verify Messages
    assert_eq!(
        problems(&pool, &expected).await,
        [
            "column 'author' of table 'posts' (post.author) does not reference table 'users'",
            "column 'editor' of table 'posts' (post.editor) has Restrict instead of Cascade for \
             deleted rows of table 'users'",
            "column 'title' of table 'posts' (post.title) does not accept NULL, but is optional",
            "column 'text' of table 'posts' (post.text) does not exist",
            "table 'posts' has no unique index over 'slug'",
            "table 'posts' has no index over 'views'",
            "table 'tags' (tag) does not exist",
        ]
    );
}

/// Tables that were written by hand do not have to look the same.
async fn equivalent_tables_are_accepted<P: TestPool>(new_pool: impl AsyncFn() -> P) {
    let pool = new_pool().await;
    let item = entity(
        "item",
        "items",
        [
            string("code").with_unique(true),
            string("group").with_index(true),
        ],
    );

    let quote = if P::DIALECT == Dialect::MySql {
        "`"
    } else {
        "\""
    };
    run(
        &pool,
        &"CREATE TABLE 'items' (
              'id' VARCHAR(36) PRIMARY KEY NOT NULL,
              'code' VARCHAR(255) UNIQUE,
              'group' VARCHAR(255),
              'extra' BIGINT
          );
          CREATE INDEX 'longer' ON 'items' ('group', 'extra');"
            .replace('\'', quote),
    )
    .await;

    check(&pool, &schema([item])).await.unwrap();
}

// -------------------- Create --------------------

async fn tables_are_created_once<P: TestPool>(new_pool: impl AsyncFn() -> P) {
    let pool = new_pool().await;
    let mut schema = auth_schema(&renamed());

    // ----- Create, Then Only Check
    create_tables(&pool, &schema).await.unwrap();
    let created = dump(&pool).await;
    assert_eq!(created.len(), 4);
    create_tables(&pool, &schema).await.unwrap();

    // ----- Do Not Change Existing Tables
    add_plugin(&mut schema);
    let error = create_tables(&pool, &schema).await.unwrap_err();
    assert!(matches!(error, MigrateError::Mismatch(_)), "{error}");
    assert_eq!(dump(&pool).await, created);

    // ----- Another Schema in the Same Database
    let other = self::schema([entity("note", "notes", [])]);
    create_tables(&pool, &other).await.unwrap();
    assert_eq!(dump(&pool).await.len(), 5);
}

async fn instances_can_start_together<P: TestPool>(new_pool: impl AsyncFn() -> P) {
    let pool = new_pool().await;
    let schema = auth_schema(&Overrides::new());

    let start = || create_tables(&pool, &schema);
    let (a, b, c, d) = tokio::join!(start(), start(), start(), start());
    for outcome in [a, b, c, d] {
        outcome.unwrap();
    }
}
