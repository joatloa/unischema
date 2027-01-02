use std::collections::{HashMap, HashSet};

use super::{EntityDef, FieldDef, Schema, SchemaError};

/// What an application may change about the schema of a library or plugin.
///
/// A plugin accepts this in its configuration and passes its entities and
/// fields through it before registering them. The application can rename tables
/// and columns and hide fields from responses. It cannot make a field accept
/// client input: only the plugin knows whether that is safe.
///
/// # Examples
///
/// ```
/// use unischema::{FieldDef, FieldType, Overrides};
///
/// // From the application.
/// let overrides = Overrides::new()
///     .column_name("user", "displayName", "display_name")
///     .hide("user", "displayName");
///
/// // In the plugin.
/// let field = FieldDef::new("displayName", "displayName", FieldType::String);
/// let field = overrides.apply_field("user", field);
///
/// assert_eq!(field.column_name(), "display_name");
/// assert!(!field.is_returned());
/// ```
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Overrides {
    tables: HashMap<String, String>,
    columns: HashMap<(String, String), String>,
    hidden: HashSet<(String, String)>,
}

impl Overrides {
    /// Creates overrides that change nothing.
    pub fn new() -> Self {
        Self::default()
    }

    // ----- Builder

    /// Stores `entity` in another table.
    #[must_use]
    pub fn table_name(mut self, entity: impl Into<String>, table: impl Into<String>) -> Self {
        self.tables.insert(entity.into(), table.into());
        self
    }

    /// Stores `field` of `entity` in another column.
    #[must_use]
    pub fn column_name(
        mut self,
        entity: impl Into<String>,
        field: impl Into<String>,
        column: impl Into<String>,
    ) -> Self {
        self.columns
            .insert((entity.into(), field.into()), column.into());
        self
    }

    /// Leaves `field` of `entity` out of responses.
    #[must_use]
    pub fn hide(mut self, entity: impl Into<String>, field: impl Into<String>) -> Self {
        self.hidden.insert((entity.into(), field.into()));
        self
    }

    // ----- Application

    /// Returns the table to use for `entity`, given the plugin's default.
    pub fn table_name_or<'a>(&'a self, entity: &str, default: &'a str) -> &'a str {
        self.tables.get(entity).map_or(default, String::as_str)
    }

    /// Applies the overrides to a field that the plugin adds to `entity`.
    #[must_use]
    pub fn apply_field(&self, entity: &str, field: FieldDef) -> FieldDef {
        let key = (entity.to_owned(), field.logical_name().to_owned());
        let field = match self.columns.get(&key) {
            Some(column) => field.with_column_name(column),
            None => field,
        };

        if self.hidden.contains(&key) {
            field.with_returned(false)
        } else {
            field
        }
    }

    /// Applies the overrides to an entity that the plugin owns.
    ///
    /// # Errors
    ///
    /// Fails if a new name is invalid or already used in the entity.
    pub fn apply_entity(&self, entity: EntityDef) -> Result<EntityDef, SchemaError> {
        let name = entity.logical_name();
        let table = self.table_name_or(name, entity.table_name());

        entity.renamed(table, |field| self.apply_field(name, field))
    }

    /// Checks that every override names something in `schema`, to catch typos.
    ///
    /// # Errors
    ///
    /// Fails with the first entity or field that does not exist.
    pub fn check(&self, schema: &Schema) -> Result<(), SchemaError> {
        for entity in self.tables.keys() {
            schema.require_entity(entity)?;
        }
        for (entity, field) in self.columns.keys().chain(&self.hidden) {
            if !schema.require_entity(entity)?.has_field(field) {
                return Err(SchemaError::FieldNotFound {
                    entity: entity.clone(),
                    field: field.clone(),
                });
            }
        }

        Ok(())
    }
}
