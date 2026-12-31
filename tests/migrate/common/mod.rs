//! Runs each test on every database, through every driver.

pub mod dump;
pub mod pools;

use std::{
    path::Path,
    sync::atomic::{AtomicU32, Ordering},
};

use unidatabase::{
    Backend, Driver, DynamicRow, ExecuteMigration, ExecuteSql, Migration, MigrationHistory,
    Migrator, Poolable, SqlTarget, Value,
};
use unischema::{
    Schema,
    migrate::{Dialect, Migrations, Script, Snapshot, compare, render_template},
};

// -------------------- Databases --------------------

/// A pool of one of the drivers, connected to an empty database.
pub trait TestPool:
    Poolable<Target: SqlTarget, Connection: Driver> + ExecuteMigration + Clone + 'static
{
    const DIALECT: Dialect = <Self as Backend>::DIALECT;

    /// The writer of migration files that belongs to the driver.
    fn migrations(directory: &Path) -> Migrations;

    /// Applies the files in `directory` with the tool of the driver.
    async fn run_files(&self, directory: &Path);

    /// Undoes the latest migration with a file for it.
    async fn undo_file(&self, directory: &Path);
}

/// Defines each test once for every database and driver.
///
/// A test is a function that receives another one, which creates a pool with an
/// empty database of its own.
macro_rules! on_every_database {
    ($($test:ident),+ $(,)?) => {
        $(
            mod $test {
                use crate::common::pools;

                #[tokio::test]
                async fn sqlx_sqlite() {
                    super::$test(pools::sqlx_sqlite).await;
                }

                #[tokio::test]
                async fn sqlx_postgres() {
                    if let Some(url) = pools::server_url("POSTGRES_URL") {
                        super::$test(async || pools::sqlx_postgres(&url).await).await;
                    }
                }

                #[tokio::test]
                async fn sqlx_mysql() {
                    if let Some(url) = pools::server_url("MYSQL_URL") {
                        super::$test(async || pools::sqlx_mysql(&url).await).await;
                    }
                }

                #[tokio::test(flavor = "multi_thread")]
                async fn diesel_sqlite() {
                    super::$test(pools::diesel_sqlite).await;
                }

                #[tokio::test(flavor = "multi_thread")]
                async fn diesel_postgres() {
                    if let Some(url) = pools::server_url("POSTGRES_URL") {
                        super::$test(async || pools::diesel_postgres(&url).await).await;
                    }
                }

                #[tokio::test(flavor = "multi_thread")]
                async fn diesel_mysql() {
                    if let Some(url) = pools::server_url("MYSQL_URL") {
                        super::$test(async || pools::diesel_mysql(&url).await).await;
                    }
                }
            }
        )+
    };
}

pub(crate) use on_every_database;

// -------------------- SQL --------------------

/// Runs any number of statements, as a migration does.
pub async fn run<P: TestPool>(pool: &P, script: &str) {
    if let Err(error) = try_run(pool, script).await {
        panic!("{error}\n{script}");
    }
}

pub async fn try_run<P: TestPool>(pool: &P, script: &str) -> Result<(), P::Error> {
    static NEXT: AtomicU32 = AtomicU32::new(0);

    let id = NEXT.fetch_add(1, Ordering::Relaxed).to_string();
    let mut db = pool;
    Migrator::new(vec![Migration::new(id, script)])
        .unwrap()
        .with_history(MigrationHistory::new("test_scripts").unwrap())
        .run(&mut db)
        .await
}

/// Runs a query with placeholders such as `{user.email}`.
pub async fn fetch<P: TestPool>(mut pool: &P, schema: &Schema, sql: &str) -> Vec<Vec<Value>> {
    let sql = render_template(sql, P::DIALECT, schema).unwrap();
    let rows: Vec<DynamicRow> = pool.execute_sql_returning(sql.as_str()).await.unwrap();

    rows.into_iter().map(|row| row.into_parts().1).collect()
}

/// The script that turns the tables of one schema into those of another, and the
/// snapshot after it.
pub fn migrate(from: &Snapshot, to: &Schema, allow_drops: bool) -> (Script, Snapshot) {
    let comparison = compare(from, to, allow_drops).unwrap();
    let script = comparison.script().unwrap();

    (script, comparison.snapshot)
}

/// Creates the tables of `schema` in an empty database.
pub async fn create<P: TestPool>(pool: &P, schema: &Schema) -> Snapshot {
    let (script, snapshot) = migrate(&Snapshot::empty(P::DIALECT).unwrap(), schema, false);
    run(pool, &script.up).await;

    snapshot
}
