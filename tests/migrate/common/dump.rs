//! Reads the structure of tables, independently of the code under test.

use std::collections::{BTreeMap, BTreeSet};

use unidatabase::{DynamicRow, ExecuteSql};
use unischema::migrate::Dialect;

use super::TestPool;

/// The structure of a database, by table.
pub type Dump = BTreeMap<String, Table>;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Table {
    pub columns: BTreeMap<String, Column>,
    /// The columns, and whether they are unique. Without the primary key.
    pub indexes: BTreeSet<(String, bool)>,
    /// `column -> table.column ON DELETE action`
    pub references: BTreeSet<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Column {
    pub data_type: String,
    pub nullable: bool,
    pub default: Option<String>,
    pub primary_key: bool,
}

// -------------------- Reading --------------------

/// Reads every table, except those that record migrations.
pub async fn dump<P: TestPool>(pool: &P) -> Dump {
    let queries = match P::DIALECT {
        Dialect::Sqlite => SQLITE,
        Dialect::Postgres => POSTGRES,
        Dialect::MySql => MYSQL,
        _ => unreachable!(),
    };
    let mut dump = Dump::new();

    // ----- Columns
    for row in rows(pool, queries.columns).await {
        let default: Option<String> = row.try_get("d").unwrap();
        let column = Column {
            data_type: text(&row, "ty").to_lowercase(),
            nullable: flag(&row, "nullable"),
            default,
            primary_key: flag(&row, "pk"),
        };
        let table = dump.entry(text(&row, "t")).or_default();
        table.columns.insert(text(&row, "c"), column);
    }

    // ----- Indexes and Foreign Keys
    for row in rows(pool, queries.indexes).await {
        let index = (text(&row, "cs"), flag(&row, "uq"));
        dump.get_mut(&text(&row, "t"))
            .unwrap()
            .indexes
            .insert(index);
    }
    for row in rows(pool, queries.references).await {
        let action = match text(&row, "a").as_str() {
            "c" => "CASCADE".to_owned(),
            "n" => "SET NULL".to_owned(),
            "r" => "RESTRICT".to_owned(),
            other => other.to_owned(),
        };
        let (from, to, id) = (text(&row, "c"), text(&row, "tt"), text(&row, "tc"));
        let table = dump.get_mut(&text(&row, "t")).unwrap();
        table
            .references
            .insert(format!("{from} -> {to}.{id} ON DELETE {action}"));
    }

    dump.retain(|name, _| !name.contains("migrations") && name != "test_scripts");
    dump
}

async fn rows<P: TestPool>(mut pool: &P, sql: &str) -> Vec<DynamicRow> {
    pool.execute_sql_returning(sql).await.unwrap()
}

fn text(row: &DynamicRow, column: &str) -> String {
    row.try_get(column).unwrap()
}

fn flag(row: &DynamicRow, column: &str) -> bool {
    row.try_get::<i64>(column).unwrap() != 0
}

// -------------------- Comparing --------------------

/// Panics if two databases differ.
///
/// Columns of `migrated` may accept `NULL` where those of `created` do not: a
/// column that is added later always does.
pub fn assert_same(migrated: &Dump, created: &Dump, context: &str) {
    let mut migrated = migrated.clone();
    for (name, table) in &mut migrated {
        for (column_name, column) in &mut table.columns {
            let created = created
                .get(name)
                .and_then(|table| table.columns.get(column_name));
            if created.is_some_and(|created| column.nullable && !created.nullable) {
                column.nullable = false;
            }
        }
    }

    assert_eq!(&migrated, created, "{context}");
}

// -------------------- Queries --------------------

struct Queries {
    columns: &'static str,
    indexes: &'static str,
    references: &'static str,
}

const SQLITE: Queries = Queries {
    columns: "
        SELECT m.name AS t, c.name AS c, c.type AS ty, c.dflt_value AS d,
            CASE WHEN c.\"notnull\" = 0 THEN 1 ELSE 0 END AS nullable, c.pk AS pk
        FROM sqlite_schema AS m JOIN pragma_table_info(m.name) AS c
        WHERE m.type = 'table' AND m.name NOT LIKE 'sqlite_%'",
    indexes: "
        SELECT t, uq, group_concat(c) AS cs FROM (
            SELECT m.name AS t, i.name AS i, i.\"unique\" AS uq, c.name AS c
            FROM sqlite_schema AS m
            JOIN pragma_index_list(m.name) AS i
            JOIN pragma_index_info(i.name) AS c
            WHERE m.type = 'table' AND i.origin <> 'pk'
            ORDER BY i.name, c.seqno
        ) GROUP BY t, i, uq",
    references: "
        SELECT m.name AS t, f.\"from\" AS c, f.\"table\" AS tt, f.\"to\" AS tc, f.on_delete AS a
        FROM sqlite_schema AS m JOIN pragma_foreign_key_list(m.name) AS f
        WHERE m.type = 'table'",
};

const POSTGRES: Queries = Queries {
    columns: "
        SELECT c.table_name::text AS t, c.column_name::text AS c, c.column_default::text AS d,
            concat(c.data_type, '(', c.character_maximum_length, c.datetime_precision, ')') AS ty,
            CASE c.is_nullable WHEN 'YES' THEN 1 ELSE 0 END AS nullable,
            (SELECT COUNT(*) FROM pg_index AS i JOIN pg_attribute AS a
                ON a.attrelid = i.indrelid AND a.attnum = i.indkey[0]
                WHERE i.indisprimary AND i.indrelid = to_regclass(quote_ident(c.table_name))
                AND a.attname = c.column_name) AS pk
        FROM information_schema.columns AS c WHERE c.table_schema = current_schema()",
    indexes: "
        SELECT t.relname::text AS t, CASE WHEN i.indisunique THEN 1 ELSE 0 END AS uq,
            (SELECT string_agg(a.attname, ',' ORDER BY k.n)
                FROM unnest(i.indkey) WITH ORDINALITY AS k(attnum, n)
                JOIN pg_attribute AS a ON a.attrelid = i.indrelid AND a.attnum = k.attnum) AS cs
        FROM pg_index AS i JOIN pg_class AS t ON t.oid = i.indrelid
        WHERE t.relnamespace = current_schema()::regnamespace AND NOT i.indisprimary",
    references: "
        SELECT t.relname::text AS t, a.attname::text AS c, r.relname::text AS tt,
            b.attname::text AS tc, f.confdeltype::text AS a
        FROM pg_constraint AS f
        JOIN pg_class AS t ON t.oid = f.conrelid
        JOIN pg_class AS r ON r.oid = f.confrelid
        JOIN pg_attribute AS a ON a.attrelid = f.conrelid AND a.attnum = f.conkey[1]
        JOIN pg_attribute AS b ON b.attrelid = f.confrelid AND b.attnum = f.confkey[1]
        WHERE f.contype = 'f' AND t.relnamespace = current_schema()::regnamespace",
};

/// MySQL creates an index for a foreign key without one. It has the name of the
/// key, and is left out.
const MYSQL: Queries = Queries {
    columns: "
        SELECT CAST(TABLE_NAME AS CHAR) AS t, CAST(COLUMN_NAME AS CHAR) AS c,
            CAST(COLUMN_TYPE AS CHAR) AS ty, CAST(COLUMN_DEFAULT AS CHAR) AS d,
            CASE IS_NULLABLE WHEN 'YES' THEN 1 ELSE 0 END AS nullable,
            CASE COLUMN_KEY WHEN 'PRI' THEN 1 ELSE 0 END AS pk
        FROM information_schema.COLUMNS WHERE TABLE_SCHEMA = DATABASE()",
    indexes: "
        SELECT CAST(TABLE_NAME AS CHAR) AS t,
            CASE MIN(NON_UNIQUE) WHEN 0 THEN 1 ELSE 0 END AS uq,
            CAST(GROUP_CONCAT(COLUMN_NAME ORDER BY SEQ_IN_INDEX) AS CHAR) AS cs
        FROM information_schema.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND INDEX_NAME <> 'PRIMARY'
            AND INDEX_NAME NOT LIKE 'fk\\_%'
        GROUP BY TABLE_NAME, INDEX_NAME",
    references: "
        SELECT CAST(k.TABLE_NAME AS CHAR) AS t, CAST(k.COLUMN_NAME AS CHAR) AS c,
            CAST(k.REFERENCED_TABLE_NAME AS CHAR) AS tt,
            CAST(k.REFERENCED_COLUMN_NAME AS CHAR) AS tc, CAST(r.DELETE_RULE AS CHAR) AS a
        FROM information_schema.KEY_COLUMN_USAGE AS k
        JOIN information_schema.REFERENTIAL_CONSTRAINTS AS r
            ON r.CONSTRAINT_SCHEMA = k.CONSTRAINT_SCHEMA AND r.CONSTRAINT_NAME = k.CONSTRAINT_NAME
        WHERE k.TABLE_SCHEMA = DATABASE()",
};
