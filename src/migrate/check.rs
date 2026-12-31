//! Compares a database with the schema, and creates its tables.

use unidatabase::{
    Backend, Dialect, Driver, ExecuteMigration, Migration, MigrationHistory, Migrator, Poolable,
    SqlTarget,
};

use super::{
    MigrateError, Snapshot, compare,
    inspect::{Table, database_error},
};
use crate::{EntityDef, FieldDef, IndexDef, Schema, schema::same_name};

/// Records which tables [`create_tables`] created.
const HISTORY: &str = "unischema_migrations";

// -------------------- Check --------------------

/// Checks that the database has every table, column, index and reference of
/// `schema`. Call it when the application starts.
///
/// It only reads. Types are not compared, and neither is anything that the
/// database has in addition. A required field may have a column that accepts
/// `NULL`, because every column that was added later does.
///
/// # Errors
///
/// Fails with [`MigrateError::Mismatch`], which lists everything that is
/// missing or different. Also fails if [`Schema::check`] does, or if the
/// database cannot be read.
pub async fn check<P>(pool: &P, schema: &Schema) -> Result<(), MigrateError>
where
    P: Poolable<Target: SqlTarget, Connection: Driver>,
{
    schema.check()?;

    let mut problems = Vec::new();
    for entity in schema.entities() {
        match Table::read(pool, entity.table_name()).await? {
            Some(table) => {
                let comparer = Comparer {
                    dialect: <P as Backend>::DIALECT,
                    schema,
                    entity,
                    table: &table,
                };
                problems.extend(comparer.problems());
            }
            None => problems.push(format!(
                "table '{}' ({}) does not exist",
                entity.table_name(),
                entity.logical_name()
            )),
        }
    }

    if problems.is_empty() {
        Ok(())
    } else {
        Err(MigrateError::Mismatch(problems))
    }
}

/// Compares one table with its entity.
struct Comparer<'a> {
    dialect: Dialect,
    schema: &'a Schema,
    entity: &'a EntityDef,
    table: &'a Table,
}

impl Comparer<'_> {
    /// Only PostgreSQL has quoted names that differ in nothing but case.
    fn is_same(&self, left: &str, right: &str) -> bool {
        match self.dialect {
            Dialect::Postgres => left == right,
            _ => same_name(left, right),
        }
    }

    fn problems(&self) -> Vec<String> {
        let table = self.entity.table_name();
        let mut problems = Vec::new();

        // ----- Columns
        for field in self.entity.fields() {
            let name = field.column_name();
            let label = format!(
                "column '{name}' of table '{table}' ({}.{})",
                self.entity.logical_name(),
                field.logical_name()
            );
            let mut columns = self.table.columns.iter();
            let Some(column) = columns.find(|column| self.is_same(&column.name, name)) else {
                problems.push(format!("{label} does not exist"));
                continue;
            };

            if !column.nullable && !field.is_required() {
                problems.push(format!("{label} does not accept NULL, but is optional"));
            }
            if let Some(problem) = self.reference_problem(field) {
                problems.push(format!("{label} {problem}"));
            }
        }

        // ----- Indexes
        for index in self.entity.indexes() {
            let columns: Vec<_> = index
                .fields
                .iter()
                .filter_map(|field| self.entity.column_name(field))
                .collect();
            if !self.has_index(&index, &columns) {
                let kind = if index.unique {
                    "unique index"
                } else {
                    "index"
                };
                let columns = columns.join("', '");
                problems.push(format!("table '{table}' has no {kind} over '{columns}'"));
            }
        }

        problems
    }

    fn reference_problem(&self, field: &FieldDef) -> Option<String> {
        let reference = field.references()?;
        let target = self.schema.entity(&reference.entity)?.table_name();

        let mut to_target = self.table.references.iter().filter(|existing| {
            self.is_same(&existing.column, field.column_name())
                && self.is_same(&existing.target_table, target)
        });
        match to_target.next() {
            None => Some(format!("does not reference table '{target}'")),
            Some(existing) if existing.on_delete != reference.on_delete => Some(format!(
                "has {:?} instead of {:?} for deleted rows of table '{target}'",
                existing.on_delete, reference.on_delete
            )),
            Some(_) => None,
        }
    }

    /// Whether an index does what `wanted` asks for. Columns after those only
    /// matter if the index has to be unique.
    fn has_index(&self, wanted: &IndexDef, columns: &[&str]) -> bool {
        self.table.indexes.iter().any(|index| {
            let starts_with = index.columns.len() >= columns.len()
                && index
                    .columns
                    .iter()
                    .zip(columns)
                    .all(|(existing, column)| self.is_same(existing, column));

            starts_with
                && (!wanted.unique || (index.unique && index.columns.len() == columns.len()))
        })
    }
}

// -------------------- Create --------------------

/// Creates every table of `schema` in a database that has none of them, and
/// otherwise only [checks](check()) them.
///
/// Use it for tests, examples and small applications that have no migration
/// files. It never changes a table, so a new field needs files, or a new
/// database.
///
/// Several instances of an application can call it at the same time: the first
/// one creates the tables, and the others wait. What was created is recorded in
/// the table `unischema_migrations`.
///
/// # Errors
///
/// As [`check`](check()). Also fails if the tables cannot be created. On MySQL,
/// which cannot undo a part of them, some may be left behind.
pub async fn create_tables<P>(pool: &P, schema: &Schema) -> Result<(), MigrateError>
where
    P: Poolable<Target: SqlTarget, Connection: Driver> + ExecuteMigration + Clone,
{
    let history = MigrationHistory::new(HISTORY).map_err(database_error)?;
    let mut db = pool;

    // ----- Create
    if !has_any_table(pool, schema).await? {
        let snapshot = Snapshot::empty(<P as Backend>::DIALECT)?;
        let script = compare(&snapshot, schema, false)?.script()?;
        // Named after its content, because several schemas can share a database.
        let mut migration = Migration::new("", script.up).with_down(script.down);
        let checksum = migration.checksum().unwrap_or_default();
        migration.id = format!("create_tables_{checksum}");

        Migrator::new(vec![migration])
            .map_err(database_error)?
            .with_history(history.clone())
            .run(&mut db)
            .await
            .map_err(database_error)?;
    }

    // ----- Check
    match check(pool, schema).await {
        Err(MigrateError::Mismatch(_)) => {
            // On MySQL, the tables of another instance appear one by one.
            // Reading the history waits until it is done.
            db.applied_migrations(&history)
                .await
                .map_err(database_error)?;
            check(pool, schema).await
        }
        outcome => outcome,
    }
}

async fn has_any_table<P>(pool: &P, schema: &Schema) -> Result<bool, MigrateError>
where
    P: Poolable<Target: SqlTarget, Connection: Driver>,
{
    for entity in schema.entities() {
        if Table::read(pool, entity.table_name()).await?.is_some() {
            return Ok(true);
        }
    }

    Ok(false)
}
