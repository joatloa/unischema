//! The check at startup, and creating tables without files.

use unischema::{
    Schema,
    migrate::{Dialect, MigrateError, check, create_tables},
};

use crate::{
    cases::{base, entity, reference, schema, string},
    common::{TestPool, on_every_database},
};

on_every_database!(problems_are_listed, tables_are_created_once);

fn notes() -> Schema {
    schema([
        entity("author", "authors", []),
        entity(
            "note",
            "notes",
            [
                reference("author", "author"),
                reference("editor", "author"),
                string("title").with_required(false),
                string("slug").with_unique(true),
                string("place").with_index(true),
                string("text"),
            ],
        ),
        entity("tag", "tags", []),
    ])
}

async fn problems_are_listed<P: TestPool>(pool: P) {
    let quote = if P::DIALECT == Dialect::MySql {
        "`"
    } else {
        "\""
    };
    let script = "
        CREATE TABLE 'authors' ('id' VARCHAR(36) PRIMARY KEY NOT NULL);
        CREATE TABLE 'notes' (
            'id' VARCHAR(36) PRIMARY KEY NOT NULL,
            'author' VARCHAR(36) NOT NULL,
            'editor' VARCHAR(36) NOT NULL,
            'title' VARCHAR(255) NOT NULL,
            'slug' VARCHAR(255) NOT NULL,
            'place' VARCHAR(255) NOT NULL,
            'extra' VARCHAR(255) NOT NULL,
            FOREIGN KEY ('editor') REFERENCES 'authors' ('id') ON DELETE RESTRICT
        );
        CREATE INDEX 'slug_index' ON 'notes' ('slug');
        CREATE INDEX 'other_index' ON 'notes' ('title', 'place');"
        .replace('\'', quote);
    pool.run_script(&script).await;

    let Err(MigrateError::Mismatch(problems)) = check(&pool, &notes()).await else {
        panic!("should not match");
    };
    assert_eq!(
        problems,
        [
            "column 'author' of table 'notes' (note.author) does not reference table 'authors'",
            "column 'editor' of table 'notes' (note.editor) has Restrict instead of Cascade for \
             deleted rows of table 'authors'",
            "column 'title' of table 'notes' (note.title) does not accept NULL, but is optional",
            "column 'text' of table 'notes' (note.text) does not exist",
            "table 'notes' has no unique index over 'slug'",
            "table 'notes' has no index over 'place'",
            "table 'tags' (tag) does not exist",
        ]
    );
}

async fn tables_are_created_once<P: TestPool>(pool: P) {
    // ----- Several Instances Start at the Same Time
    let mut schema = base();
    let start = || create_tables(&pool, &schema);
    let (a, b, c) = tokio::join!(start(), start(), start());
    for outcome in [a, b, c] {
        outcome.unwrap();
    }

    // ----- Another Schema in the Same Database
    create_tables(&pool, &self::schema([entity("tag", "tags", [])]))
        .await
        .unwrap();

    // ----- Existing Tables Do Not Change
    let author = schema.require_entity_mut("author").unwrap();
    author.add_field(string("bio")).unwrap();
    let error = create_tables(&pool, &schema).await.unwrap_err();
    assert!(matches!(error, MigrateError::Mismatch(problems) if problems.len() == 1));
}
