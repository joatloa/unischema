//! What the tables look like after the last migration file.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use unidatabase::Dialect;

use super::{MigrateError, names};
use crate::{EntityDef, FieldDef, FieldType, IndexDef, OnDelete, schema::index_name};

/// The format that this version of the crate reads and writes.
const VERSION: u32 = 1;

// -------------------- Snapshot --------------------

/// The tables as they are after the last migration file.
///
/// It is compared with a [`Schema`](crate::Schema) to find out what changed, by
/// logical name. That way, a renamed column is not mistaken for a new one.
///
/// Stored as JSON with sorted keys, so that a change to it is easy to review.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    version: u32,

    /// The database for which the files are written.
    database: Database,

    /// The tables, by the logical name of the entity.
    pub(super) entities: BTreeMap<String, TableSnapshot>,

    /// The data steps that were written, or not needed.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub(super) data_steps: BTreeSet<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Database {
    Sqlite,
    Postgres,
    MySql,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct TableSnapshot {
    pub(super) table: String,

    /// The columns, by the logical name of the field.
    pub(super) fields: BTreeMap<String, ColumnSnapshot>,

    /// The indexes, by their name in the database. It cannot be derived again,
    /// because an index keeps its name when its table is renamed.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(super) indexes: BTreeMap<String, IndexSnapshot>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct ColumnSnapshot {
    pub(super) column: String,
    #[serde(rename = "type")]
    pub(super) field_type: FieldType,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) length: Option<u32>,

    /// Whether the column accepts `NULL`, which it can even if the field is
    /// required.
    pub(super) nullable: bool,

    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) references: Option<ReferenceSnapshot>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct ReferenceSnapshot {
    pub(super) entity: String,
    pub(super) on_delete: OnDelete,

    /// The name of the foreign key. SQLite does not use it.
    pub(super) constraint: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct IndexSnapshot {
    /// The logical names of the fields.
    pub(super) fields: Vec<String>,
    pub(super) unique: bool,
}

impl Snapshot {
    // ----- Construction

    /// Creates the snapshot of an empty database.
    ///
    /// # Errors
    ///
    /// Fails if `dialect` is not SQLite, PostgreSQL or MySQL.
    pub fn empty(dialect: Dialect) -> Result<Self, MigrateError> {
        let database = match dialect {
            Dialect::Sqlite => Database::Sqlite,
            Dialect::Postgres => Database::Postgres,
            Dialect::MySql => Database::MySql,
            _ => return Err(MigrateError::UnsupportedDialect),
        };

        Ok(Self {
            version: VERSION,
            database,
            entities: BTreeMap::new(),
            data_steps: BTreeSet::new(),
        })
    }

    // ----- JSON

    /// Reads a snapshot.
    ///
    /// # Errors
    ///
    /// Fails if `json` is not a snapshot, or one of a newer format.
    pub fn from_json(json: &str) -> Result<Self, MigrateError> {
        // Look at the version first: another format may not parse at all.
        #[derive(Deserialize)]
        struct Header {
            version: u32,
        }
        let invalid = |error: serde_json::Error| MigrateError::Snapshot(error.to_string());

        let Header { version } = serde_json::from_str(json).map_err(invalid)?;
        if version != VERSION {
            return Err(MigrateError::Snapshot(format!(
                "it has version {version}, but this version of Unischema reads version {VERSION}"
            )));
        }

        serde_json::from_str(json).map_err(invalid)
    }

    /// Writes the snapshot as indented JSON.
    pub fn to_json(&self) -> String {
        let mut json = serde_json::to_string_pretty(self)
            .expect("a snapshot only has strings as keys, and no value that fails");
        json.push('\n');
        json
    }

    // ----- Accessors

    /// The database for which the snapshot was made.
    pub fn dialect(&self) -> Dialect {
        match self.database {
            Database::Sqlite => Dialect::Sqlite,
            Database::Postgres => Dialect::Postgres,
            Database::MySql => Dialect::MySql,
        }
    }

    /// Whether there are no tables yet.
    pub fn is_empty(&self) -> bool {
        self.entities.is_empty()
    }

    // ----- Changes

    /// Adds the table of `entity`, with all columns and indexes.
    pub(super) fn add_table(&mut self, entity: &EntityDef) {
        let name = entity.logical_name();
        let table = TableSnapshot {
            table: entity.table_name().to_owned(),
            fields: BTreeMap::new(),
            indexes: BTreeMap::new(),
        };
        self.entities.insert(name.to_owned(), table);

        for field in entity.fields() {
            self.add_column(name, field, !field.is_required());
        }
        for index in entity.indexes() {
            self.add_index(name, index);
        }
    }

    /// Adds the column of `field` to a table that exists.
    pub(super) fn add_column(&mut self, entity: &str, field: &FieldDef, nullable: bool) {
        let references = field.references().map(|reference| {
            let table = &self.entities[entity].table;
            let name = format!("fk_{table}_{}", field.column_name());

            ReferenceSnapshot {
                entity: reference.entity.clone(),
                on_delete: reference.on_delete,
                constraint: self.free_name(name),
            }
        });
        let column = ColumnSnapshot {
            column: field.column_name().to_owned(),
            field_type: field.field_type(),
            length: match field.field_type() {
                FieldType::String => field.max_length(),
                _ => None,
            },
            nullable,
            references,
        };

        self.table_mut(entity)
            .fields
            .insert(field.logical_name().to_owned(), column);
    }

    /// Adds an index over columns that exist, and returns its name.
    pub(super) fn add_index(&mut self, entity: &str, index: IndexDef) -> String {
        let table = &self.entities[entity];
        let columns: Vec<_> = index
            .fields
            .iter()
            .map(|field| table.fields[field].column.as_str())
            .collect();
        let name = self.free_name(index_name(&table.table, &columns));

        let index = IndexSnapshot {
            fields: index.fields,
            unique: index.unique,
        };
        self.table_mut(entity).indexes.insert(name.clone(), index);
        name
    }

    pub(super) fn table_mut(&mut self, entity: &str) -> &mut TableSnapshot {
        self.entities
            .get_mut(entity)
            .expect("the caller only names entities that are in the snapshot")
    }

    /// Changes `name` until nothing else has it. A renamed table keeps the names
    /// of its indexes, which a new table with the old name would use again.
    ///
    /// Tables, indexes and constraints share one namespace here, as some of them
    /// do in each database.
    fn free_name(&self, name: String) -> String {
        let taken = self.entities.values().flat_map(|table| {
            let constraints = table
                .fields
                .values()
                .filter_map(|column| column.references.as_ref())
                .map(|reference| &reference.constraint);

            table
                .indexes
                .keys()
                .chain(constraints)
                .chain([&table.table])
        });

        names::free(name, &taken.map(String::as_str).collect::<Vec<_>>())
    }
}
