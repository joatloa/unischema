//! Reads which tables a database has.

use unidatabase::{
    Backend, Dialect, Driver, DynamicRow, ExecuteSql, Poolable, SqlTarget, Statement,
};

use super::MigrateError;
use crate::OnDelete;

// -------------------- Table --------------------

/// The parts of a table that a schema describes.
pub(super) struct Table {
    pub(super) columns: Vec<Column>,
    pub(super) indexes: Vec<Index>,
    pub(super) references: Vec<ForeignKey>,
}

pub(super) struct Column {
    pub(super) name: String,
    pub(super) nullable: bool,
}

/// An index, including those of primary keys and unique constraints.
pub(super) struct Index {
    name: String,
    pub(super) columns: Vec<String>,
    pub(super) unique: bool,
}

/// A foreign key of a single column.
pub(super) struct ForeignKey {
    pub(super) column: String,
    pub(super) target_table: String,
    pub(super) on_delete: OnDelete,
}

impl Table {
    /// Reads a table, or returns `None` if it does not exist.
    pub(super) async fn read<P>(pool: &P, table: &str) -> Result<Option<Self>, MigrateError>
    where
        P: Poolable<Target: SqlTarget, Connection: Driver>,
    {
        let queries = Queries::new(<P as Backend>::DIALECT, table)?;

        // ----- Columns
        let columns = rows(pool, queries.columns)
            .await?
            .iter()
            .map(|row| {
                Ok(Column {
                    name: text(row, "name")?,
                    nullable: flag(row, "nullable")?,
                })
            })
            .collect::<Result<Vec<_>, MigrateError>>()?;
        if columns.is_empty() {
            return Ok(None);
        }

        // ----- Indexes, With One Row for Each Column
        let mut indexes: Vec<Index> = Vec::new();
        for row in rows(pool, queries.indexes).await? {
            let name = text(&row, "name")?;
            let column = text(&row, "column_name")?;
            match indexes.last_mut() {
                Some(index) if index.name == name => index.columns.push(column),
                _ => indexes.push(Index {
                    name,
                    columns: vec![column],
                    unique: flag(&row, "is_unique")?,
                }),
            }
        }

        // ----- Foreign Keys
        let references = rows(pool, queries.references)
            .await?
            .iter()
            .map(|row| {
                Ok(ForeignKey {
                    column: text(row, "column_name")?,
                    target_table: text(row, "target_table")?,
                    on_delete: match text(row, "on_delete")?.as_str() {
                        "CASCADE" | "c" => OnDelete::Cascade,
                        "SET NULL" | "n" => OnDelete::SetNull,
                        // `NO ACTION`, the default, only differs in when it is
                        // checked.
                        _ => OnDelete::Restrict,
                    },
                })
            })
            .collect::<Result<_, MigrateError>>()?;

        Ok(Some(Self {
            columns,
            indexes,
            references,
        }))
    }
}

// -------------------- Queries --------------------

struct Queries {
    columns: String,
    /// Without indexes on expressions or on a part of the rows.
    indexes: String,
    /// Without keys of several columns.
    references: String,
}

impl Queries {
    /// The schema does not accept table names with quotes or backslashes, so
    /// they can be part of the text.
    fn new(dialect: Dialect, table: &str) -> Result<Self, MigrateError> {
        match dialect {
            Dialect::Sqlite => Ok(Self::sqlite(table)),
            Dialect::Postgres => Ok(Self::postgres(table)),
            Dialect::MySql => Ok(Self::mysql(table)),
            _ => Err(MigrateError::UnsupportedDialect),
        }
    }

    fn sqlite(table: &str) -> Self {
        Self {
            columns: format!(
                "SELECT name AS name, \
                 CASE WHEN \"notnull\" = 0 AND pk = 0 THEN 1 ELSE 0 END AS nullable \
                 FROM pragma_table_info('{table}')"
            ),
            indexes: format!(
                "SELECT i.name AS name, c.name AS column_name, i.\"unique\" AS is_unique \
                 FROM pragma_index_list('{table}') AS i \
                 JOIN pragma_index_info(i.name) AS c \
                 WHERE i.partial = 0 AND NOT EXISTS (\
                 SELECT 1 FROM pragma_index_info(i.name) AS e WHERE e.name IS NULL) \
                 ORDER BY i.name, c.seqno"
            ),
            references: format!(
                "SELECT MIN(\"from\") AS column_name, MIN(\"table\") AS target_table, \
                 MIN(on_delete) AS on_delete \
                 FROM pragma_foreign_key_list('{table}') GROUP BY id HAVING COUNT(*) = 1"
            ),
        }
    }

    /// Finds the table through the search path, as queries do.
    fn postgres(table: &str) -> Self {
        let table = format!("to_regclass('\"{table}\"')");

        Self {
            columns: format!(
                "SELECT attname::text AS name, \
                 CASE WHEN attnotnull THEN 0 ELSE 1 END AS nullable \
                 FROM pg_attribute \
                 WHERE attrelid = {table} AND attnum > 0 AND NOT attisdropped"
            ),
            indexes: format!(
                "SELECT i.indexrelid::text AS name, a.attname::text AS column_name, \
                 CASE WHEN i.indisunique THEN 1 ELSE 0 END AS is_unique \
                 FROM pg_index AS i \
                 CROSS JOIN LATERAL unnest(i.indkey) WITH ORDINALITY AS k(attnum, position) \
                 JOIN pg_attribute AS a ON a.attrelid = i.indrelid AND a.attnum = k.attnum \
                 WHERE i.indrelid = {table} AND i.indpred IS NULL AND i.indexprs IS NULL \
                 AND k.position <= i.indnkeyatts \
                 ORDER BY i.indexrelid, k.position"
            ),
            references: format!(
                "SELECT a.attname::text AS column_name, t.relname::text AS target_table, \
                 c.confdeltype::text AS on_delete \
                 FROM pg_constraint AS c \
                 JOIN pg_attribute AS a ON a.attrelid = c.conrelid AND a.attnum = c.conkey[1] \
                 JOIN pg_class AS t ON t.oid = c.confrelid \
                 WHERE c.conrelid = {table} AND c.contype = 'f' AND cardinality(c.conkey) = 1"
            ),
        }
    }

    /// Without the casts, MySQL returns some names as bytes.
    fn mysql(table: &str) -> Self {
        let filter = format!("TABLE_SCHEMA = DATABASE() AND TABLE_NAME = '{table}'");

        Self {
            columns: format!(
                "SELECT CAST(COLUMN_NAME AS CHAR) AS name, \
                 CASE WHEN IS_NULLABLE = 'YES' THEN 1 ELSE 0 END AS nullable \
                 FROM information_schema.COLUMNS WHERE {filter}"
            ),
            indexes: format!(
                "SELECT CAST(INDEX_NAME AS CHAR) AS name, \
                 CAST(COLUMN_NAME AS CHAR) AS column_name, \
                 CASE WHEN NON_UNIQUE = 0 THEN 1 ELSE 0 END AS is_unique \
                 FROM information_schema.STATISTICS \
                 WHERE {filter} AND INDEX_NAME NOT IN (\
                 SELECT INDEX_NAME FROM information_schema.STATISTICS \
                 WHERE {filter} AND COLUMN_NAME IS NULL) \
                 ORDER BY INDEX_NAME, SEQ_IN_INDEX"
            ),
            references: format!(
                "SELECT CAST(MIN(k.COLUMN_NAME) AS CHAR) AS column_name, \
                 CAST(MIN(k.REFERENCED_TABLE_NAME) AS CHAR) AS target_table, \
                 CAST(MIN(r.DELETE_RULE) AS CHAR) AS on_delete \
                 FROM information_schema.KEY_COLUMN_USAGE AS k \
                 JOIN information_schema.REFERENTIAL_CONSTRAINTS AS r \
                 ON r.CONSTRAINT_SCHEMA = k.CONSTRAINT_SCHEMA \
                 AND r.CONSTRAINT_NAME = k.CONSTRAINT_NAME AND r.TABLE_NAME = k.TABLE_NAME \
                 WHERE k.TABLE_SCHEMA = DATABASE() AND k.TABLE_NAME = '{table}' \
                 GROUP BY k.CONSTRAINT_NAME HAVING COUNT(*) = 1"
            ),
        }
    }
}

// -------------------- Rows --------------------

pub(super) fn database_error<E>(error: E) -> MigrateError
where
    E: std::error::Error + Send + Sync + 'static,
{
    MigrateError::Database(Box::new(error))
}

async fn rows<P>(mut pool: &P, sql: String) -> Result<Vec<DynamicRow>, MigrateError>
where
    P: Poolable<Target: SqlTarget, Connection: Driver>,
{
    pool.execute_sql_returning(Statement::from(sql))
        .await
        .map_err(database_error)
}

fn text(row: &DynamicRow, column: &str) -> Result<String, MigrateError> {
    row.try_get(column).map_err(database_error)
}

fn flag(row: &DynamicRow, column: &str) -> Result<bool, MigrateError> {
    let value: i64 = row.try_get(column).map_err(database_error)?;

    Ok(value != 0)
}
