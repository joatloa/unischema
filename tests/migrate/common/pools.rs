//! Creates empty databases.

use std::{
    path::Path,
    sync::atomic::{AtomicU32, Ordering},
};

use diesel_async::{
    AsyncConnection, AsyncMigrationHarness, SimpleAsyncConnection,
    pooled_connection::{AsyncDieselConnectionManager, ManagerConfig, deadpool::Pool},
};
use diesel_migrations::{FileBasedMigrations, MigrationHarness};
use sqlx::{MySqlPool, PgPool, SqlitePool, mysql::MySqlPoolOptions, sqlite::SqlitePoolOptions};
use unidatabase::adapter::diesel::{mysql, postgres, sqlite};
use unischema::migrate::Migrations;

use super::TestPool;

// -------------------- Names --------------------

/// Reads a server URL. Returns `None` to skip the test locally; panics in CI.
pub fn server_url(variable: &str) -> Option<String> {
    let url = std::env::var(variable).ok();

    if url.is_none() {
        assert!(
            std::env::var_os("CI").is_none(),
            "{variable} must be set in CI"
        );
        eprintln!("skipping test: {variable} is not set");
    }

    url
}

fn next_name() -> String {
    static NEXT: AtomicU32 = AtomicU32::new(0);

    format!(
        "unischema_{}_{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    )
}

/// Creates a schema, and returns a URL whose connections use it.
async fn postgres_url(url: &str) -> String {
    let name = next_name();
    let admin = PgPool::connect(url).await.unwrap();
    sqlx::raw_sql(&format!("CREATE SCHEMA {name}"))
        .execute(&admin)
        .await
        .unwrap();
    admin.close().await;

    format!("{url}?options=-csearch_path%3D{name}")
}

/// Creates a database, and returns its URL.
async fn mysql_url(url: &str) -> String {
    let name = next_name();
    let admin = MySqlPool::connect(url).await.unwrap();
    sqlx::raw_sql(&format!("CREATE DATABASE {name}"))
        .execute(&admin)
        .await
        .unwrap();
    admin.close().await;

    let (server, _) = url.rsplit_once('/').unwrap();
    format!("{server}/{name}")
}

// -------------------- SQLx --------------------

/// An in-memory database belongs to its connection, so there is only one.
pub async fn sqlx_sqlite() -> SqlitePool {
    SqlitePoolOptions::new()
        .max_connections(1)
        .connect("sqlite::memory:")
        .await
        .unwrap()
}

pub async fn sqlx_postgres(url: &str) -> PgPool {
    PgPool::connect(&postgres_url(url).await).await.unwrap()
}

pub async fn sqlx_mysql(url: &str) -> MySqlPool {
    MySqlPoolOptions::new()
        .connect(&mysql_url(url).await)
        .await
        .unwrap()
}

macro_rules! sqlx_pool {
    ($($Pool:ty),+) => {
        $(
            impl TestPool for $Pool {
                fn migrations(directory: &Path) -> Migrations {
                    Migrations::sqlx(directory, Self::DIALECT).read_only(false)
                }

                async fn run_files(&self, directory: &Path) {
                    let migrator = sqlx::migrate::Migrator::new(directory).await.unwrap();
                    migrator.run(self).await.unwrap();
                }

                async fn undo_file(&self, directory: &Path) {
                    let migrator = sqlx::migrate::Migrator::new(directory).await.unwrap();
                    let applied: Vec<(i64,)> =
                        sqlx::query_as("SELECT version FROM _sqlx_migrations ORDER BY version")
                            .fetch_all(self)
                            .await
                            .unwrap();
                    let target = applied.iter().rev().nth(1).map_or(0, |(version,)| *version);
                    migrator.undo(self, target).await.unwrap();
                }
            }
        )+
    };
}

sqlx_pool!(SqlitePool, PgPool, MySqlPool);

// -------------------- Diesel --------------------

/// Creates a pool whose connections run `$setup` first.
macro_rules! new_diesel_pool {
    ($Connection:ty, $url:expr, $size:literal, $setup:literal) => {{
        let mut config = ManagerConfig::<$Connection>::default();
        config.custom_setup = Box::new(|url| {
            Box::pin(async move {
                let mut connection = <$Connection>::establish(url).await?;
                connection
                    .batch_execute($setup)
                    .await
                    .map_err(|error| diesel::ConnectionError::BadConnection(error.to_string()))?;
                Ok(connection)
            })
        });
        let manager = AsyncDieselConnectionManager::new_with_config($url, config);

        Pool::builder(manager).max_size($size).build().unwrap()
    }};
}

pub async fn diesel_sqlite() -> sqlite::SqlitePool {
    new_diesel_pool!(
        sqlite::SqliteConnection,
        ":memory:",
        1,
        "PRAGMA foreign_keys = ON"
    )
}

pub async fn diesel_postgres(url: &str) -> postgres::PgPool {
    new_diesel_pool!(
        postgres::PgConnection,
        postgres_url(url).await,
        5,
        "SELECT 1"
    )
}

pub async fn diesel_mysql(url: &str) -> mysql::MySqlPool {
    new_diesel_pool!(
        mysql::MySqlConnection,
        mysql_url(url).await,
        5,
        "SET time_zone = '+00:00'"
    )
}

macro_rules! diesel_pool {
    ($($Pool:ty),+) => {
        $(
            impl TestPool for $Pool {
                fn migrations(directory: &Path) -> Migrations {
                    Migrations::diesel(directory, Self::DIALECT).read_only(false)
                }

                async fn run_files(&self, directory: &Path) {
                    let files = FileBasedMigrations::from_path(directory).unwrap();
                    let mut harness = AsyncMigrationHarness::new(self.get().await.unwrap());
                    harness.run_pending_migrations(files).unwrap();
                }

                async fn undo_file(&self, directory: &Path) {
                    let files = FileBasedMigrations::from_path(directory).unwrap();
                    let mut harness = AsyncMigrationHarness::new(self.get().await.unwrap());
                    harness.revert_last_migration(files).unwrap();
                }
            }
        )+
    };
}

diesel_pool!(sqlite::SqlitePool, postgres::PgPool, mysql::MySqlPool);
