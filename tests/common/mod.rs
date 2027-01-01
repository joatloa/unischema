//! Runs a test on every database, through every driver.

// Not every test target uses all of it.
#![allow(dead_code)]

pub mod pools;

use std::{
    path::Path,
    sync::atomic::{AtomicU32, Ordering},
};

use unidatabase::{
    Backend, Driver, ExecuteMigration, Migration, Migrator, Poolable, SqlTarget, Transactionable,
};
use unischema::migrate::{Dialect, Migrations};

/// A pool with an empty database of its own.
pub trait TestPool:
    Poolable<Target: SqlTarget, Connection: Driver + Transactionable<Transaction: Driver>>
    + ExecuteMigration
    + Clone
    + 'static
{
    const DIALECT: Dialect = <Self as Backend>::DIALECT;

    /// The writer of migration files that belongs to the driver.
    fn migrations(directory: &Path) -> Migrations;

    /// Applies the files in `directory` with the library of the driver.
    async fn run_files(&self, directory: &Path);

    /// Undoes the latest file.
    async fn undo_file(&self, directory: &Path);

    /// Runs any number of statements, as a migration does.
    async fn run_script(&self, script: &str) {
        static NEXT: AtomicU32 = AtomicU32::new(0);

        let id = NEXT.fetch_add(1, Ordering::Relaxed).to_string();
        let migrator = Migrator::new(vec![Migration::new(id, script)]).unwrap();
        if let Err(error) = migrator.run(&mut &*self).await {
            panic!("{error}\n{script}");
        }
    }
}

/// Defines each test for every database and driver. A test is a function that
/// receives a pool.
macro_rules! on_every_database {
    ($($test:ident),+ $(,)?) => {
        $(
            mod $test {
                use crate::common::pools;

                #[tokio::test(flavor = "multi_thread")]
                async fn sqlx_sqlite() {
                    super::$test(pools::sqlx_sqlite().await).await;
                }

                #[tokio::test(flavor = "multi_thread")]
                async fn sqlx_postgres() {
                    if let Some(url) = pools::postgres_url().await {
                        super::$test(pools::sqlx_postgres(&url).await).await;
                    }
                }

                #[tokio::test(flavor = "multi_thread")]
                async fn sqlx_mysql() {
                    if let Some(url) = pools::mysql_url().await {
                        super::$test(pools::sqlx_mysql(&url).await).await;
                    }
                }

                #[tokio::test(flavor = "multi_thread")]
                async fn diesel_sqlite() {
                    super::$test(pools::diesel_sqlite()).await;
                }

                #[tokio::test(flavor = "multi_thread")]
                async fn diesel_postgres() {
                    if let Some(url) = pools::postgres_url().await {
                        super::$test(pools::diesel_postgres(url)).await;
                    }
                }

                #[tokio::test(flavor = "multi_thread")]
                async fn diesel_mysql() {
                    if let Some(url) = pools::mysql_url().await {
                        super::$test(pools::diesel_mysql(url)).await;
                    }
                }
            }
        )+
    };
}

pub(crate) use on_every_database;
