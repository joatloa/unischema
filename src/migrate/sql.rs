//! Writes changes as SQL.

use chrono::{DateTime, Timelike, Utc};
use serde_json::Value;
use unidatabase::Dialect;
use uniquery::{
    AlterTable, Column as ColumnDefinition, Constraint, CreateIndex, CreateTable, DropIndex,
    DropTable, Reference, Update,
    compiler::{CompileError, CompiledQuery, DialectKind},
    lit,
    node::{ColumnDataType, OnModifyForeignAction, SqlValue},
};

use super::{
    MigrateError,
    change::{Change, Column, Existing, ForeignKey, Index, Kind, Table, TableIndex},
};
use crate::{FieldType, OnDelete};

// -------------------- Script --------------------

/// Changes as SQL, with a comment for each.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Script {
    /// Applies the changes.
    pub up: String,
    /// Undoes them. Data that was dropped or moved does not come back.
    pub down: String,
}

pub(super) fn script(changes: &[Change], dialect: Dialect) -> Result<Script, MigrateError> {
    let writer = Writer::new(dialect)?;

    // ----- Apply
    let up = changes
        .iter()
        .map(|change| writer.section(change))
        .collect::<Result<Vec<_>, _>>()?;

    // ----- Undo, in the Opposite Order
    let down = changes
        .iter()
        .rev()
        .map(|change| match change.reverse() {
            Some(change) => writer.section(&change),
            None => Ok(format!("-- Not undone: {change}\n")),
        })
        .collect::<Result<Vec<_>, _>>()?;

    Ok(Script {
        up: up.join("\n"),
        down: down.join("\n"),
    })
}

// -------------------- Writer --------------------

struct Writer {
    dialect: Dialect,
    compiler: DialectKind,
}

/// The SQL of one change.
type Statements = Result<Vec<String>, MigrateError>;

impl Writer {
    fn new(dialect: Dialect) -> Result<Self, MigrateError> {
        let compiler = match dialect {
            Dialect::Sqlite => DialectKind::Sqlite,
            Dialect::Postgres => DialectKind::Postgres,
            Dialect::MySql => DialectKind::Mysql,
            _ => return Err(MigrateError::UnsupportedDialect),
        };

        Ok(Self { dialect, compiler })
    }

    /// A comment and the statements of a change.
    fn section(&self, change: &Change) -> Result<String, MigrateError> {
        let mut section = format!("-- {change}\n");
        for statement in self.statements(&change.0)? {
            section.push_str(statement.trim().trim_end_matches(';'));
            section.push_str(";\n");
        }
        Ok(section)
    }

    fn statements(&self, kind: &Kind) -> Statements {
        match kind {
            // ----- Tables
            Kind::CreateTable(table) => self.create_table(table),
            Kind::DropTable(table) => {
                let query = DropTable::new(&table.name).compile_with(self.compiler);
                Ok(vec![text(query)?])
            }
            Kind::RenameTable { from, to, .. } => {
                Ok(vec![self.alter(AlterTable::new(from).rename_to(to))?])
            }

            // ----- Columns
            Kind::AddColumn {
                table,
                column,
                indexes,
                existing,
            } => self.add_column(table, column, indexes, existing),
            Kind::DropColumn {
                table,
                column,
                indexes,
            } => self.drop_column(table, column, indexes),
            Kind::RenameColumn {
                table, from, to, ..
            } => Ok(vec![
                self.alter(AlterTable::new(table).rename_column(from, to))?,
            ]),

            // ----- Indexes
            Kind::CreateIndex(TableIndex { table, index, .. }) => {
                Ok(vec![self.create_index(table, index)?])
            }
            Kind::DropIndex(index) => self.drop_index(index),

            // ----- Data
            Kind::DataStep { sql, .. } => Ok(vec![sql.clone()]),
        }
    }

    fn alter(&self, query: AlterTable) -> Result<String, MigrateError> {
        text(query.compile_with(self.compiler))
    }

    // -------------------- Tables --------------------

    fn create_table(&self, table: &Table) -> Statements {
        // ----- Columns
        let mut query = CreateTable::new(&table.name);
        for column in &table.columns {
            let mut definition = self.column(column);
            if !column.nullable {
                definition = definition.not_null();
            }
            query = query.column(definition);
        }

        // ----- Foreign Keys
        if self.dialect != Dialect::Sqlite {
            for column in &table.columns {
                if let Some(reference) = &column.reference {
                    query = query.constraint(foreign_key(reference));
                }
            }
        }

        // ----- Indexes
        let mut statements = vec![break_lines(&text(query.compile_with(self.compiler))?)];
        for index in &table.indexes {
            statements.push(self.create_index(&table.name, index)?);
        }

        Ok(statements)
    }

    // -------------------- Columns --------------------

    /// The definition of a column, without `NOT NULL`.
    ///
    /// SQLite can only add or drop a foreign key together with its column, so
    /// there it is part of the definition. MySQL before 9.0 ignores it there
    /// without an error, so elsewhere it is a constraint of its own.
    fn column(&self, column: &Column) -> ColumnDefinition {
        let definition = ColumnDefinition::new(&column.name, self.data_type(column));

        match &column.reference {
            Some(reference) if self.dialect == Dialect::Sqlite => {
                definition.references(target(reference))
            }
            None if column.is_id() => definition.primary_key(),
            _ => definition,
        }
    }

    fn data_type(&self, column: &Column) -> ColumnDataType {
        use ColumnDataType as Type;
        let custom = |name: &str| Type::Custom(name.to_owned());

        let (sqlite, postgres, mysql) = match column.field_type {
            FieldType::Id => return Type::VarcharN(36),
            FieldType::String => return column.length.map_or(Type::Text, Type::VarcharN),
            FieldType::Boolean => return Type::Boolean,
            FieldType::Integer => (Type::Integer, Type::BigInt, Type::BigInt),
            FieldType::Float => (Type::Real, Type::DoublePrecision, custom("double")),
            FieldType::DateTime => (Type::Timestamp, Type::TimestampN(6), Type::DateTimeN(6)),
            FieldType::Json => (Type::Text, Type::Jsonb, Type::Json),
            FieldType::Bytes => (Type::Blob, Type::Bytea, custom("longblob")),
        };

        match self.dialect {
            Dialect::Postgres => postgres,
            Dialect::MySql => mysql,
            _ => sqlite,
        }
    }

    /// Adds a column that accepts `NULL`, whether the field is required or not:
    /// SQLite cannot add another one to a table with rows.
    fn add_column(
        &self,
        table: &str,
        column: &Column,
        indexes: &[Index],
        existing: &Existing,
    ) -> Statements {
        // ----- Column
        let query = AlterTable::new(table).add_column(self.column(column));
        let mut statements = vec![self.alter(query)?];

        // ----- Existing Rows
        if let Existing::Filled(value) = existing {
            let value = literal(value, column.field_type).ok_or_else(|| {
                MigrateError::Sql(format!("'{}' has no usable default", column.path))
            })?;
            let query = Update::table(table).set(column.name.as_str(), lit(value));
            statements.push(text(query.compile_with(self.compiler))?);
        }

        // ----- Foreign Key and Indexes
        if let Some(reference) = &column.reference
            && self.dialect != Dialect::Sqlite
        {
            let query = AlterTable::new(table).add_constraint(foreign_key(reference));
            statements.push(self.alter(query)?);
        }
        for index in indexes {
            statements.push(self.create_index(table, index)?);
        }

        Ok(statements)
    }

    /// Drops what depends on the column first, which only PostgreSQL does on its
    /// own.
    fn drop_column(&self, table: &str, column: &Column, indexes: &[Index]) -> Statements {
        let mut statements = Vec::new();
        if let Some(reference) = &column.reference
            && self.dialect != Dialect::Sqlite
        {
            let query = AlterTable::new(table).drop_constraint(reference.name.as_str());
            statements.push(self.alter(query)?);
        }
        for index in indexes {
            statements.push(self.drop_index_only(table, index)?);
        }

        let query = AlterTable::new(table).drop_column(&column.name);
        statements.push(self.alter(query)?);
        Ok(statements)
    }

    // -------------------- Indexes --------------------

    fn create_index(&self, table: &str, index: &Index) -> Result<String, MigrateError> {
        let columns: Vec<_> = index.columns.iter().map(String::as_str).collect();
        let query = CreateIndex::new(&index.name).on(table).columns(columns);
        let query = if index.unique { query.unique() } else { query };

        text(query.compile_with(self.compiler))
    }

    fn drop_index(&self, index: &TableIndex) -> Statements {
        let drop = self.drop_index_only(&index.table, &index.index)?;

        match &index.reference {
            // MySQL refuses to drop the last index of a foreign key. It creates
            // another one if the key is added again.
            Some(reference) if self.dialect == Dialect::MySql => {
                let table = || AlterTable::new(&index.table);
                Ok(vec![
                    self.alter(table().drop_constraint(reference.name.as_str()))?,
                    drop,
                    self.alter(table().add_constraint(foreign_key(reference)))?,
                ])
            }
            _ => Ok(vec![drop]),
        }
    }

    fn drop_index_only(&self, table: &str, index: &Index) -> Result<String, MigrateError> {
        let query = DropIndex::new(&index.name);
        let query = match self.dialect {
            Dialect::MySql => query.on(table),
            _ => query,
        };

        text(query.compile_with(self.compiler))
    }
}

// -------------------- Foreign Keys --------------------

fn target(reference: &ForeignKey) -> Reference {
    let on_delete = match reference.on_delete {
        OnDelete::Cascade => OnModifyForeignAction::Cascade,
        OnDelete::SetNull => OnModifyForeignAction::SetNull,
        OnDelete::Restrict => OnModifyForeignAction::Restrict,
    };

    Reference::to(&reference.target_table, reference.target_column.as_str()).on_delete(on_delete)
}

fn foreign_key(reference: &ForeignKey) -> Constraint {
    Constraint::foreign_key(reference.column.as_str(), target(reference)).name(&reference.name)
}

// -------------------- Text --------------------

/// Takes the text of a statement. A file cannot contain bound parameters, so
/// there must not be any.
fn text(query: Result<CompiledQuery, CompileError>) -> Result<String, MigrateError> {
    let query = query.map_err(|error| MigrateError::Sql(error.to_string()))?;
    if !query.parameters.is_empty() {
        return Err(MigrateError::Sql(format!(
            "a statement has parameters: {}",
            query.sql
        )));
    }

    Ok(query.sql)
}

/// Converts a default into the value that a row would have.
///
/// Returns `None` if the value does not have the type of the field.
fn literal(value: &Value, field_type: FieldType) -> Option<SqlValue> {
    Some(match field_type {
        FieldType::Id | FieldType::String => SqlValue::Text(value.as_str()?.to_owned()),
        FieldType::Integer => SqlValue::Int(value.as_i64()?),
        FieldType::Float => SqlValue::Float(value.as_f64()?),
        FieldType::Boolean => SqlValue::Bool(value.as_bool()?),
        FieldType::DateTime => {
            // The databases keep microseconds, in UTC.
            let time = DateTime::parse_from_rfc3339(value.as_str()?).ok()?;
            let time = time.with_timezone(&Utc).naive_utc();
            let microseconds = time.nanosecond() / 1_000 * 1_000;
            SqlValue::Timestamp(time.with_nanosecond(microseconds)?)
        }
        FieldType::Json => SqlValue::Json(value.clone()),
        FieldType::Bytes => SqlValue::Bytes(
            value
                .as_array()?
                .iter()
                .map(|byte| byte.as_u64().and_then(|byte| u8::try_from(byte).ok()))
                .collect::<Option<_>>()?,
        ),
    })
}

/// Puts every column and constraint of a `CREATE TABLE` on its own line, so that
/// it can be reviewed.
fn break_lines(sql: &str) -> String {
    let mut lines = String::with_capacity(sql.len() * 2);
    let mut depth = 0;
    let mut quoted = false;
    let mut characters = sql.chars().peekable();

    while let Some(character) = characters.next() {
        // Names can contain any of these characters.
        if matches!(character, '"' | '`') {
            quoted = !quoted;
        }
        match character {
            _ if quoted => lines.push(character),
            '(' => {
                depth += 1;
                lines.push_str(if depth == 1 { "(\n    " } else { "(" });
            }
            ')' => {
                depth -= 1;
                lines.push_str(if depth == 0 { "\n)" } else { ")" });
            }
            ',' if depth == 1 => {
                lines.push_str(",\n    ");
                characters.next_if_eq(&' ');
            }
            _ => lines.push(character),
        }
    }

    lines
}
