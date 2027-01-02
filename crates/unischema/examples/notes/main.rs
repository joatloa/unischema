//! An API for notes, whose fields come from two modules.
//!
//! - `notes` has the table and an endpoint. It does not know about colors.
//! - `colors` adds a field to every note.
//!
//! Run it with `cargo run --example notes --all-features`.
//!
//! The files in `migrations` are generated. After a change to a module, update
//! them with `cargo test --example notes --all-features`.

mod colors;
mod notes;

use std::path::Path;

use serde_json::json;
use sqlx::{migrate::Migrator, sqlite::SqlitePoolOptions};
use uniroute::test::{TestRequest, call_and_read_body_json};
use unischema::{Schema, SchemaError, migrate::check};

const MIGRATIONS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/examples/notes/migrations");

/// Every module adds what it needs.
fn schema() -> Result<Schema, SchemaError> {
    let mut schema = Schema::new();

    schema.set_registrant("module 'notes'");
    notes::register(&mut schema)?;
    schema.set_registrant("module 'colors'");
    colors::register(&mut schema)?;

    schema.check()?;
    Ok(schema)
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    // ----- Database
    // One connection, because an in-memory database belongs to it.
    let pool = SqlitePoolOptions::new()
        .max_connections(1)
        .connect("sqlite::memory:")
        .await?;
    Migrator::new(Path::new(MIGRATIONS))
        .await?
        .run(&pool)
        .await?;

    // ----- Startup
    let schema = schema()?;
    check(&pool, &schema).await?;
    let router = notes::router(schema, pool)?;

    // ----- Requests, Which a Server Would Receive
    for body in [
        json!({"title": "Groceries", "color": "green"}),
        json!({"title": "Ideas"}),
        json!({"title": "Taxes", "color": "invisible"}),
    ] {
        let request = TestRequest::post().uri("/notes").set_json(&body);
        let answer = call_and_read_body_json(&router, request).await?;
        println!("{body}\n  -> {answer}");
    }

    Ok(())
}

#[test]
fn migrations_are_up_to_date() {
    use unischema::migrate::{Dialect, Migrations};

    Migrations::sqlx(MIGRATIONS, Dialect::Sqlite)
        .name("notes")
        .sync(&schema().unwrap())
        .unwrap();
}
