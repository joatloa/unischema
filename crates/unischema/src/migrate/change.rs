//! One change to the database, with the names that apply when it runs.

use std::fmt;

use serde_json::Value;

use super::snapshot::{ColumnSnapshot, Snapshot};
use crate::{FieldType, OnDelete};

// -------------------- Parts --------------------

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Table {
    pub(super) entity: String,
    pub(super) name: String,
    pub(super) columns: Vec<Column>,
    pub(super) indexes: Vec<Index>,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Column {
    /// The logical names, as `entity.field`.
    pub(super) path: String,
    pub(super) name: String,
    pub(super) field_type: FieldType,
    pub(super) length: Option<u32>,
    pub(super) nullable: bool,
    pub(super) reference: Option<ForeignKey>,
}

impl Column {
    pub(super) fn is_id(&self) -> bool {
        self.field_type == FieldType::Id && self.reference.is_none()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct ForeignKey {
    pub(super) name: String,
    pub(super) column: String,
    pub(super) target_table: String,
    pub(super) target_column: String,
    pub(super) on_delete: OnDelete,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Index {
    pub(super) name: String,
    pub(super) columns: Vec<String>,
    pub(super) unique: bool,
}

/// What happens to the rows that exist when a column is added.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Existing {
    /// The field is optional, so they have no value.
    Null,
    /// The field is required, but nothing says which value they should have.
    Missing,
    /// They get the default of the field.
    Filled(Value),
}

// -------------------- Change --------------------

/// One change to the database, such as a new table or a renamed column.
///
/// Its [`Display`](fmt::Display) says what it does, in terms of the schema.
#[derive(Clone, Debug, PartialEq)]
pub struct Change(pub(super) Kind);

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Kind {
    CreateTable(Table),
    DropTable(Table),
    RenameTable {
        entity: String,
        from: String,
        to: String,
    },
    AddColumn {
        table: String,
        column: Column,
        /// The indexes over only this column.
        indexes: Vec<Index>,
        existing: Existing,
    },
    DropColumn {
        table: String,
        column: Column,
        indexes: Vec<Index>,
    },
    RenameColumn {
        path: String,
        table: String,
        from: String,
        to: String,
    },
    CreateIndex(TableIndex),
    DropIndex(TableIndex),
    DataStep {
        id: String,
        sql: String,
    },
}

/// An index together with what is needed to drop it.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct TableIndex {
    pub(super) entity: String,
    pub(super) table: String,
    pub(super) index: Index,

    /// The foreign key of the first column. MySQL needs an index for it, and
    /// does not drop the last one.
    pub(super) reference: Option<ForeignKey>,
}

impl Change {
    /// The change that undoes this one, if there is one. Data does not come
    /// back.
    pub(super) fn reverse(&self) -> Option<Self> {
        let kind = match self.0.clone() {
            // ----- Tables
            Kind::CreateTable(table) => Kind::DropTable(table),
            Kind::DropTable(table) => Kind::CreateTable(table),
            Kind::RenameTable { entity, from, to } => Kind::RenameTable {
                entity,
                from: to,
                to: from,
            },

            // ----- Columns
            Kind::AddColumn {
                table,
                column,
                indexes,
                ..
            } => Kind::DropColumn {
                table,
                column,
                indexes,
            },
            Kind::DropColumn {
                table,
                column,
                indexes,
            } => Kind::AddColumn {
                table,
                column,
                indexes,
                existing: Existing::Null,
            },
            Kind::RenameColumn {
                path,
                table,
                from,
                to,
            } => Kind::RenameColumn {
                path,
                table,
                from: to,
                to: from,
            },

            // ----- Indexes
            Kind::CreateIndex(index) => Kind::DropIndex(index),
            Kind::DropIndex(index) => Kind::CreateIndex(index),

            // ----- Data
            Kind::DataStep { .. } => return None,
        };

        Some(Self(kind))
    }
}

impl fmt::Display for Change {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.0 {
            Kind::CreateTable(table) => {
                write!(
                    formatter,
                    "Create table '{}' ({})",
                    table.name, table.entity
                )
            }
            Kind::DropTable(table) => {
                write!(
                    formatter,
                    "Drop table '{}' ({}) with its rows",
                    table.name, table.entity
                )
            }
            Kind::RenameTable { entity, from, to } => {
                write!(formatter, "Rename table '{from}' to '{to}' ({entity})")
            }
            Kind::AddColumn {
                table,
                column,
                existing,
                ..
            } => {
                let (name, path) = (&column.name, &column.path);
                write!(formatter, "Add column '{name}' to table '{table}' ({path})")?;
                match existing {
                    Existing::Null => Ok(()),
                    Existing::Missing => formatter
                        .write_str(". It is required, but existing rows do not get a value"),
                    Existing::Filled(_) => {
                        formatter.write_str(", and fill existing rows with the default")
                    }
                }
            }
            Kind::DropColumn { table, column, .. } => {
                let (name, path) = (&column.name, &column.path);
                write!(
                    formatter,
                    "Drop column '{name}' of table '{table}' ({path}) with its values"
                )
            }
            Kind::RenameColumn {
                path,
                table,
                from,
                to,
            } => write!(
                formatter,
                "Rename column '{from}' of table '{table}' to '{to}' ({path})"
            ),
            Kind::CreateIndex(TableIndex { table, index, .. }) => {
                let kind = if index.unique {
                    "unique index"
                } else {
                    "index"
                };
                let columns = index.columns.join("', '");
                write!(
                    formatter,
                    "Create {kind} over '{columns}' of table '{table}'"
                )
            }
            Kind::DropIndex(TableIndex { table, index, .. }) => {
                write!(formatter, "Drop index '{}' of table '{table}'", index.name)
            }
            Kind::DataStep { id, .. } => write!(formatter, "Move data: {id}"),
        }
    }
}

// -------------------- Resolving --------------------

/// Looks up the parts of changes, under the names that a snapshot has.
impl Snapshot {
    pub(super) fn resolve_table(&self, entity: &str) -> Table {
        let table = &self.entities[entity];
        let mut columns: Vec<_> = table
            .fields
            .keys()
            .map(|field| self.resolve_column(entity, field))
            .collect();
        // The snapshot sorts them by name. The ID comes first by convention.
        columns.sort_by_key(|column| !column.is_id());

        Table {
            entity: entity.to_owned(),
            name: table.table.clone(),
            columns,
            indexes: table
                .indexes
                .keys()
                .map(|name| self.resolve_index(entity, name).index)
                .collect(),
        }
    }

    pub(super) fn resolve_column(&self, entity: &str, field: &str) -> Column {
        let column = &self.entities[entity].fields[field];

        Column {
            path: format!("{entity}.{field}"),
            name: column.column.clone(),
            field_type: column.field_type,
            length: column.length,
            nullable: column.nullable,
            reference: self.resolve_reference(column),
        }
    }

    pub(super) fn resolve_index(&self, entity: &str, name: &str) -> TableIndex {
        let table = &self.entities[entity];
        let index = &table.indexes[name];
        let columns = index.fields.iter().map(|field| &table.fields[field]);

        TableIndex {
            entity: entity.to_owned(),
            table: table.table.clone(),
            reference: columns
                .clone()
                .next()
                .and_then(|column| self.resolve_reference(column)),
            index: Index {
                name: name.to_owned(),
                columns: columns.map(|column| column.column.clone()).collect(),
                unique: index.unique,
            },
        }
    }

    fn resolve_reference(&self, column: &ColumnSnapshot) -> Option<ForeignKey> {
        let reference = column.references.as_ref()?;
        let target = self.entities.get(&reference.entity)?;
        let id = target
            .fields
            .values()
            .find(|column| column.field_type == FieldType::Id && column.references.is_none())?;

        Some(ForeignKey {
            name: reference.constraint.clone(),
            column: column.column.clone(),
            target_table: target.table.clone(),
            target_column: id.column.clone(),
            on_delete: reference.on_delete,
        })
    }
}
