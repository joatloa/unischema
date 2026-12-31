//! Finds out what changed between a snapshot and a schema.

use super::{
    MigrateError, Script,
    change::{Change, Existing, Kind},
    names, render_template,
    snapshot::{ColumnSnapshot, Snapshot},
    sql,
};
use crate::{EntityDef, FieldDef, FieldType, Schema, schema::same_name};

// -------------------- Comparison --------------------

/// The difference between a [`Snapshot`] and a [`Schema`].
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct Comparison {
    /// What has to be done, in this order.
    pub changes: Vec<Change>,

    /// Tables and columns that the schema does not have any more. They stay,
    /// unless drops are allowed.
    pub unused: Vec<String>,

    /// Changes that have to be made by hand, with the reason. As long as there
    /// are any, the others should not be applied either.
    pub refused: Vec<String>,

    /// The tables after `changes`.
    pub snapshot: Snapshot,
}

impl Comparison {
    /// Writes the changes as SQL.
    ///
    /// # Errors
    ///
    /// Fails with [`MigrateError::Refused`] if a change has to be made by hand.
    pub fn script(&self) -> Result<Script, MigrateError> {
        if !self.refused.is_empty() {
            return Err(MigrateError::Refused(self.refused.clone()));
        }

        sql::script(&self.changes, self.snapshot.dialect())
    }
}

/// Compares the tables in `snapshot` with those that `schema` describes.
///
/// | Difference | Result |
/// | --- | --- |
/// | New entity, field or index | It is created |
/// | Same logical name, other table or column | It is renamed |
/// | New required field with a fixed default | Existing rows get the default |
/// | Index is gone | It is dropped |
/// | Entity or field is gone | It is unused, or dropped with `allow_drops` |
/// | Other type, length or reference | Refused, because SQLite would have to copy the table |
///
/// Neither a database nor files are used.
///
/// # Examples
///
/// ```
/// use unischema::{
///     EntityDef, FieldDef, FieldType, Schema,
///     migrate::{Dialect, Snapshot, compare},
/// };
///
/// let mut schema = Schema::new();
/// schema.register_entity(
///     EntityDef::new("user", "users").with_field(FieldDef::new("id", "id", FieldType::Id))?,
/// )?;
///
/// let comparison = compare(&Snapshot::empty(Dialect::Sqlite)?, &schema, false)?;
/// assert_eq!(comparison.changes[0].to_string(), "Create table 'users' (user)");
///
/// // The result is the start of the next comparison.
/// let comparison = compare(&comparison.snapshot, &schema, false)?;
/// assert!(comparison.changes.is_empty());
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
///
/// # Errors
///
/// Fails if [`Schema::check`] does, or if a data step refers to an unknown name.
pub fn compare(
    snapshot: &Snapshot,
    schema: &Schema,
    allow_drops: bool,
) -> Result<Comparison, MigrateError> {
    schema.check()?;
    let entities = schema.creation_order()?;

    let mut comparer = Comparer {
        schema,
        entities,
        allow_drops,
        is_new: snapshot.is_empty(),
        changes: Vec::new(),
        unused: Vec::new(),
        refused: Vec::new(),
        snapshot: snapshot.clone(),
    };

    // ----- Look for Problems
    comparer.check_columns();
    comparer.find_unused();
    comparer.check_taken_names();

    // The changes rely on what was just checked.
    if comparer.refused.is_empty() {
        // Dropping comes last, so that data steps can still read old columns.
        comparer.drop_indexes();
        comparer.rename();
        comparer.create_tables();
        comparer.add_columns();
        comparer.create_indexes();
        comparer.add_data_steps()?;
        if allow_drops {
            comparer.drop_unused();
        }
    }

    Ok(Comparison {
        changes: comparer.changes,
        unused: comparer.unused,
        refused: comparer.refused,
        snapshot: comparer.snapshot,
    })
}

/// Collects the changes, and applies each one to the snapshot.
struct Comparer<'a> {
    schema: &'a Schema,
    entities: Vec<&'a EntityDef>,
    allow_drops: bool,
    is_new: bool,

    changes: Vec<Change>,
    unused: Vec<String>,
    refused: Vec<String>,
    snapshot: Snapshot,
}

impl<'a> Comparer<'a> {
    fn push(&mut self, kind: Kind) {
        self.changes.push(Change(kind));
    }

    /// The entities that already have a table.
    fn existing(&self) -> Vec<&'a EntityDef> {
        self.entities
            .iter()
            .filter(|entity| self.snapshot.entities.contains_key(entity.logical_name()))
            .copied()
            .collect()
    }

    /// The fields of a table that `entity` does not have any more.
    fn unused_fields(&self, entity: &EntityDef) -> Vec<String> {
        self.snapshot.entities[entity.logical_name()]
            .fields
            .keys()
            .filter(|field| !entity.has_field(field))
            .cloned()
            .collect()
    }

    /// The tables that the schema does not have any more.
    fn unused_entities(&self) -> Vec<String> {
        self.snapshot
            .entities
            .keys()
            .filter(|name| self.schema.entity(name).is_none())
            .cloned()
            .collect()
    }

    // -------------------- Problems --------------------

    /// Refuses changes to columns that SQLite cannot make.
    fn check_columns(&mut self) {
        for entity in self.existing() {
            let table = &self.snapshot.entities[entity.logical_name()];
            for field in entity.fields() {
                let path = format!("{}.{}", entity.logical_name(), field.logical_name());
                match table.fields.get(field.logical_name()) {
                    Some(column) => {
                        let problems = column_problems(&path, column, field);
                        self.refused.extend(problems);
                    }
                    None if field.is_id() => self.refused.push(format!(
                        "'{path}' is a new ID, but table '{}' already exists. Create another table \
                         and move the rows, or change the logical name in the snapshot if only \
                         that is new",
                        table.table
                    )),
                    None => {}
                }
            }
        }
    }

    /// Lists what is unused, and refuses what would get in the way.
    fn find_unused(&mut self) {
        // ----- Columns
        for entity in self.existing() {
            let name = entity.logical_name();
            for field in self.unused_fields(entity) {
                let table = &self.snapshot.entities[name];
                let column = &table.fields[&field];
                let label = format!(
                    "column '{}' of table '{}' ({name}.{field})",
                    column.column, table.table
                );

                if column.field_type == FieldType::Id && column.references.is_none() {
                    self.refused
                        .push(format!("{label} is an ID, which cannot be removed"));
                } else if self.allow_drops {
                    // Dropped later.
                } else if column.nullable {
                    self.unused.push(label);
                } else {
                    self.refused.push(format!(
                        "{label} is not used any more, but does not accept NULL, so that new rows \
                         could not be inserted. Allow drops, or make the column nullable by hand \
                         and set `nullable` in the snapshot"
                    ));
                }
            }
        }

        // ----- Tables
        if !self.allow_drops {
            for name in self.unused_entities() {
                let table = &self.snapshot.entities[&name].table;
                self.unused.push(format!("table '{table}' ({name})"));
            }
        }
    }

    /// Refuses names that something unused still has. Even if it can be
    /// dropped, that happens last.
    fn check_taken_names(&mut self) {
        let mut refused = Vec::new();
        let mut check = |kind: &str, new: &str, path: String, old: &str, old_path: String| {
            if same_name(new, old) {
                refused.push(format!(
                    "{kind} '{new}' ({path}) still belongs to '{old_path}', which is not used any \
                     more. If both are the same, change the logical name in the snapshot. \
                     Otherwise drop the old one first, in a migration of its own"
                ));
            }
        };

        // ----- Tables
        for unused in self.unused_entities() {
            let table = &self.snapshot.entities[&unused].table;
            for entity in &self.entities {
                let name = entity.logical_name().to_owned();
                check("table", entity.table_name(), name, table, unused.clone());
            }
        }

        // ----- Columns
        for entity in self.existing() {
            let name = entity.logical_name();
            for unused in self.unused_fields(entity) {
                let column = &self.snapshot.entities[name].fields[&unused].column;
                for field in entity.fields() {
                    let path = format!("{name}.{}", field.logical_name());
                    let unused = format!("{name}.{unused}");
                    check("column", field.column_name(), path, column, unused);
                }
            }
        }

        self.refused.extend(refused);
    }

    // -------------------- Changes --------------------

    /// Drops indexes that are not declared any more. Those that contain an
    /// unused column stay with it.
    fn drop_indexes(&mut self) {
        for entity in self.existing() {
            let name = entity.logical_name();
            let wanted = entity.indexes();
            let dropped: Vec<_> = self.snapshot.entities[name]
                .indexes
                .iter()
                .filter(|(_, index)| index.fields.iter().all(|field| entity.has_field(field)))
                .filter(|(_, index)| {
                    !wanted.iter().any(|wanted| {
                        wanted.fields == index.fields && wanted.unique == index.unique
                    })
                })
                .map(|(index, _)| index.clone())
                .collect();

            for index in dropped {
                self.push(Kind::DropIndex(self.snapshot.resolve_index(name, &index)));
                self.snapshot.table_mut(name).indexes.remove(&index);
            }
        }
    }

    fn rename(&mut self) {
        let existing = self.existing();

        // ----- Tables
        let tables = existing
            .iter()
            .map(|entity| {
                let current = &self.snapshot.entities[entity.logical_name()].table;
                (current.clone(), entity.table_name().to_owned())
            })
            .collect();
        let others = self
            .unused_entities()
            .iter()
            .map(|name| self.snapshot.entities[name].table.clone())
            .collect();
        for (position, from, to) in rename_steps(tables, others) {
            let entity = existing[position].logical_name();
            self.snapshot.table_mut(entity).table.clone_from(&to);
            self.push(Kind::RenameTable {
                entity: entity.to_owned(),
                from,
                to,
            });
        }

        // ----- Columns
        for entity in existing {
            let name = entity.logical_name();
            let table = self.snapshot.entities[name].clone();
            let fields: Vec<_> = entity
                .fields()
                .iter()
                .filter(|field| table.fields.contains_key(field.logical_name()))
                .collect();
            let columns = fields
                .iter()
                .map(|field| {
                    let current = &table.fields[field.logical_name()].column;
                    (current.clone(), field.column_name().to_owned())
                })
                .collect();
            let others = self
                .unused_fields(entity)
                .iter()
                .map(|field| table.fields[field].column.clone())
                .collect();

            for (position, from, to) in rename_steps(columns, others) {
                let field = fields[position].logical_name();
                let columns = &mut self.snapshot.table_mut(name).fields;
                if let Some(column) = columns.get_mut(field) {
                    column.column.clone_from(&to);
                }
                self.push(Kind::RenameColumn {
                    path: format!("{name}.{field}"),
                    table: table.table.clone(),
                    from,
                    to,
                });
            }
        }
    }

    fn create_tables(&mut self) {
        for entity in self.entities.clone() {
            let name = entity.logical_name();
            if self.snapshot.entities.contains_key(name) {
                continue;
            }

            self.snapshot.add_table(entity);
            let mut table = self.snapshot.resolve_table(name);
            // The order of the schema is easier to read than that of the
            // snapshot.
            table.columns.sort_by_key(|column| {
                entity
                    .fields()
                    .iter()
                    .position(|field| field.column_name() == column.name)
            });
            self.push(Kind::CreateTable(table));
        }
    }

    fn add_columns(&mut self) {
        for entity in self.existing() {
            let name = entity.logical_name();
            for field in entity.fields() {
                let field_name = field.logical_name();
                if self.snapshot.entities[name].fields.contains_key(field_name) {
                    continue;
                }

                // ----- Column
                self.snapshot.add_column(name, field, true);

                // ----- Its Own Indexes
                let mut indexes = Vec::new();
                for index in entity.indexes() {
                    if index.fields == [field_name] {
                        let index = self.snapshot.add_index(name, index);
                        indexes.push(self.snapshot.resolve_index(name, &index).index);
                    }
                }

                self.push(Kind::AddColumn {
                    table: entity.table_name().to_owned(),
                    column: self.snapshot.resolve_column(name, field_name),
                    indexes,
                    existing: existing_rows(field),
                });
            }
        }
    }

    fn create_indexes(&mut self) {
        for entity in self.existing() {
            let name = entity.logical_name();
            for index in entity.indexes() {
                let exists = self.snapshot.entities[name]
                    .indexes
                    .values()
                    .any(|other| other.fields == index.fields && other.unique == index.unique);
                if !exists {
                    let index = self.snapshot.add_index(name, index);
                    self.push(Kind::CreateIndex(self.snapshot.resolve_index(name, &index)));
                }
            }
        }
    }

    /// Adds the data steps that were not written yet. A new database has no old
    /// data, so there they only count as written.
    fn add_data_steps(&mut self) -> Result<(), MigrateError> {
        for step in self.schema.data_steps() {
            let sql = render_template(&step.sql, self.snapshot.dialect(), self.schema)?;
            if self.snapshot.data_steps.insert(step.id.clone()) && !self.is_new {
                self.push(Kind::DataStep {
                    id: step.id.clone(),
                    sql,
                });
            }
        }

        Ok(())
    }

    fn drop_unused(&mut self) {
        // ----- Columns
        for entity in self.existing() {
            let name = entity.logical_name();
            for field in self.unused_fields(entity) {
                let (own, shared): (Vec<_>, Vec<_>) = self.snapshot.entities[name]
                    .indexes
                    .iter()
                    .filter(|(_, index)| index.fields.contains(&field))
                    .map(|(index, _)| self.snapshot.resolve_index(name, index))
                    .partition(|index| index.index.columns.len() == 1);

                for index in own.iter().chain(&shared) {
                    let indexes = &mut self.snapshot.table_mut(name).indexes;
                    indexes.remove(&index.index.name);
                }
                for index in shared {
                    self.push(Kind::DropIndex(index));
                }

                self.push(Kind::DropColumn {
                    table: entity.table_name().to_owned(),
                    column: self.snapshot.resolve_column(name, &field),
                    indexes: own.into_iter().map(|index| index.index).collect(),
                });
                self.snapshot.table_mut(name).fields.remove(&field);
            }
        }

        // ----- Tables, Each Before Those That It References
        let mut remaining = self.unused_entities();
        while !remaining.is_empty() {
            let is_referenced = |name: &String| {
                remaining
                    .iter()
                    .filter(|other| *other != name)
                    .any(|other| {
                        let mut columns = self.snapshot.entities[other].fields.values();
                        columns.any(|column| {
                            let references = column.references.as_ref();
                            references.is_some_and(|reference| reference.entity == *name)
                        })
                    })
            };
            let Some(position) = remaining.iter().position(|name| !is_referenced(name)) else {
                self.refused.push(format!(
                    "the unused entities '{}' reference each other in a circle. Drop their tables \
                     by hand, and remove them from the snapshot",
                    remaining.join("', '")
                ));
                return;
            };

            let name = remaining.remove(position);
            self.push(Kind::DropTable(self.snapshot.resolve_table(&name)));
            self.snapshot.entities.remove(&name);
        }
    }
}

// -------------------- Columns --------------------

/// Compares a column with its field, and explains what has to be done by hand.
fn column_problems(path: &str, column: &ColumnSnapshot, field: &FieldDef) -> Vec<String> {
    let mut problems = Vec::new();
    let by_hand = "Write a migration that changes the column, and then change";

    // ----- Type
    if column.field_type != field.field_type() {
        problems.push(format!(
            "'{path}' changed its type from {:?} to {:?}. {by_hand} `type` in the snapshot",
            column.field_type,
            field.field_type()
        ));
        return problems;
    }

    // ----- Length
    let length = match field.field_type() {
        FieldType::String => field.max_length(),
        _ => None,
    };
    if column.length != length {
        let describe = |length: Option<u32>| match length {
            Some(length) => format!("{length} characters"),
            None => "no limit".to_owned(),
        };
        problems.push(format!(
            "'{path}' changed its maximum length from {} to {}. An index limits a string to 255 \
             characters, so `with_max_length` can keep the old length. {by_hand} `length` in the \
             snapshot",
            describe(column.length),
            describe(length)
        ));
    }

    // ----- Nullability
    if !column.nullable && !field.is_required() {
        problems.push(format!(
            "'{path}' became optional, but its column does not accept NULL. {by_hand} `nullable` \
             in the snapshot"
        ));
    }

    // ----- Reference
    let old = column
        .references
        .as_ref()
        .map(|reference| (reference.entity.as_str(), reference.on_delete));
    let new = field
        .references()
        .map(|reference| (reference.entity.as_str(), reference.on_delete));
    if old != new {
        problems.push(format!(
            "'{path}' changed what it references, or what happens when that is deleted. {by_hand} \
             `references` in the snapshot"
        ));
    }

    problems
}

/// Whether the default of `field` can be given to rows that exist.
fn existing_rows(field: &FieldDef) -> Existing {
    if !field.is_required() {
        return Existing::Null;
    }

    match field.fixed_default() {
        // The same value in every row would not be unique.
        Some(default) if !field.is_unique() => Existing::Filled(default.clone()),
        _ => Existing::Missing,
    }
}

// -------------------- Renaming --------------------

/// Orders renames, given as current and new names, so that no name is used
/// twice at any time. `others` are names that stay.
///
/// Where names are swapped, or only differ in case, one of them gets a temporary
/// name first. Returns the position of each rename with the names of the step.
fn rename_steps(
    mut names: Vec<(String, String)>,
    others: Vec<String>,
) -> Vec<(usize, String, String)> {
    let mut steps = Vec::new();

    loop {
        let pending: Vec<_> = (0..names.len())
            .filter(|&position| names[position].0 != names[position].1)
            .collect();
        let Some(&first) = pending.first() else {
            return steps;
        };

        let is_free = |name: &str| !names.iter().any(|(current, _)| same_name(current, name));
        let (position, to) = match pending
            .iter()
            .find(|&&position| is_free(&names[position].1))
        {
            Some(&position) => (position, names[position].1.clone()),
            None => {
                let taken: Vec<_> = names
                    .iter()
                    .flat_map(|(current, new)| [current.as_str(), new.as_str()])
                    .chain(others.iter().map(String::as_str))
                    .collect();
                (
                    first,
                    names::free(format!("{}_old", names[first].0), &taken),
                )
            }
        };

        let from = std::mem::replace(&mut names[position].0, to.clone());
        steps.push((position, from, to));
    }
}
