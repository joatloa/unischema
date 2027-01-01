//! Entities, their fields, and the registry that holds them.

mod entity;
mod error;
mod field;
mod name;
mod overrides;
mod owner;

pub use entity::{EntityDef, EntityName, IndexDef};
pub use error::{FieldError, FieldErrorKind, SchemaError};
pub use field::{FieldDef, FieldType, OnDelete, Reference};
pub use overrides::Overrides;
pub use owner::Owner;

pub(crate) use name::same_name;
use name::validate_name;
#[cfg(any(feature = "migrate", feature = "rows"))]
pub(crate) use name::{index_name, shorten};

/// The values of additional fields, by logical name.
#[cfg(any(feature = "http", feature = "rows"))]
pub type AdditionalFields = serde_json::Map<String, serde_json::Value>;

// -------------------- Data Step --------------------

/// SQL that moves existing data, for an update that changes how it is stored.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct DataStep {
    /// Identifies the step for good, such as `billing/split-names`.
    pub id: String,
    /// The SQL, with placeholders such as `{user}` and `{user.email}` for the
    /// names of tables and columns.
    pub sql: String,
}

// -------------------- Schema --------------------

/// The tables of an application, described by everyone who needs some.
///
/// The schema is independent of any database driver. It records which entities
/// exist, which table each one lives in, and which column and type back each
/// logical field. Entity names, tables, logical field names within an entity
/// and columns within an entity are unique.
///
/// # Examples
///
/// ```
/// use unischema::{EntityDef, FieldDef, FieldType, Schema};
///
/// // A module registers its entity.
/// let mut schema = Schema::new();
/// schema.set_registrant("module 'users'");
/// schema.register_entity(
///     EntityDef::new("user", "users").with_field(FieldDef::new("id", "id", FieldType::Id))?,
/// )?;
///
/// // Another one extends it.
/// schema.set_registrant("module 'profiles'");
/// schema
///     .require_entity_mut("user")?
///     .add_field(FieldDef::new("bio", "bio", FieldType::String).with_required(false))?;
///
/// let bio = schema.require_entity("user")?.field("bio").unwrap();
/// assert_eq!(bio.owner().to_string(), "module 'profiles'");
/// schema.check()?;
/// # Ok::<(), unischema::SchemaError>(())
/// ```
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Schema {
    entities: Vec<EntityDef>,
    data_steps: Vec<DataStep>,

    /// Who owns what is registered without naming an owner.
    registrant: Owner,
}

impl Schema {
    // ----- Construction

    /// Creates an empty schema registry.
    pub fn new() -> Self {
        Self::default()
    }

    // ----- Builder

    /// Makes `registrant` the owner of entities and fields registered from now
    /// on, and of those without an owner.
    ///
    /// Call it before each module or plugin registers what it needs.
    pub fn set_registrant(&mut self, registrant: impl Into<Owner>) {
        let registrant = registrant.into();
        for entity in &mut self.entities {
            entity.set_registrant(&registrant);
        }
        self.registrant = registrant;
    }

    /// Registers a new entity.
    ///
    /// Fails without modifying the registry if a name is invalid, or if the
    /// logical entity name or database table is already registered. Tables are
    /// compared without regard to case.
    ///
    /// Fields that are added afterwards are
    /// [additional](EntityDef::additional_fields).
    pub fn register_entity(&mut self, mut entity: EntityDef) -> Result<(), SchemaError> {
        validate_name("entity", entity.logical_name())?;
        validate_name("table", entity.table_name())?;

        if self.entity(entity.logical_name()).is_some() {
            return Err(SchemaError::EntityAlreadyExists(
                entity.logical_name().to_owned(),
            ));
        }

        if let Some(existing) = self
            .entities
            .iter()
            .find(|e| same_name(e.table_name(), entity.table_name()))
        {
            return Err(SchemaError::TableConflict {
                table: entity.table_name().to_owned(),
                existing_entity: existing.logical_name().to_owned(),
            });
        }

        entity.set_registrant(&self.registrant);
        entity.complete();
        self.entities.push(entity);
        Ok(())
    }

    /// Registers the entity that a struct describes. Its fields are those of the
    /// struct, and fields that are added afterwards are
    /// [additional](EntityDef::additional_fields).
    ///
    /// To apply [`Overrides`], pass [`Entity::describe`](crate::rows::Entity::describe)
    /// through them and to [`register_entity`](Self::register_entity).
    ///
    /// # Errors
    ///
    /// As [`register_entity`](Self::register_entity).
    #[cfg(feature = "rows")]
    pub fn register<E: crate::rows::Entity>(&mut self) -> Result<(), SchemaError> {
        self.register_entity(E::describe()?)
    }

    /// Registers multiple entities atomically.
    ///
    /// Each entity is checked using the same rules as
    /// [`register_entity`](Self::register_entity).
    ///
    /// If any entity fails registration, the registry remains unchanged.
    /// This is useful when a module contributes several related entities
    /// that should either all be registered or none.
    pub fn register_entities<I>(&mut self, entities: I) -> Result<(), SchemaError>
    where
        I: IntoIterator<Item = EntityDef>,
    {
        let mut candidate = self.clone();

        entities
            .into_iter()
            .try_for_each(|entity| candidate.register_entity(entity))?;

        *self = candidate;
        Ok(())
    }

    /// Registers SQL that moves existing data, for example into a new column.
    ///
    /// It is written into the next migration file, after the changes to tables,
    /// and never again. A new database does not get it, because it has no old
    /// data. See [`DataStep::sql`] for the placeholders.
    ///
    /// # Errors
    ///
    /// Fails if a step with the same identifier is registered.
    pub fn data_step(
        &mut self,
        id: impl Into<String>,
        sql: impl Into<String>,
    ) -> Result<(), SchemaError> {
        let id = id.into();
        if self.data_steps.iter().any(|step| step.id == id) {
            return Err(SchemaError::DataStepAlreadyExists(id));
        }

        self.data_steps.push(DataStep {
            id,
            sql: sql.into(),
        });
        Ok(())
    }

    // ----- Checks

    /// Checks everything that can only be known once all entities and fields
    /// are registered.
    ///
    /// # Errors
    ///
    /// Fails if a field can never work, see
    /// [`FieldDef::check_definition`], if it references an entity that does not
    /// exist or has no ID, or if entities reference each other in a circle.
    pub fn check(&self) -> Result<(), SchemaError> {
        for entity in &self.entities {
            for field in entity.fields() {
                let invalid = |reason| entity.invalid_field(field, reason);
                field.check_definition().map_err(invalid)?;

                let Some(reference) = field.references() else {
                    continue;
                };
                let target = &reference.entity;
                match self.entity(target) {
                    None => {
                        return Err(invalid(format!(
                            "references entity '{target}', which is not registered"
                        )));
                    }
                    Some(entity) if entity.id_field().is_none() => {
                        return Err(invalid(format!(
                            "references entity '{target}', which has no ID"
                        )));
                    }
                    Some(_) => {}
                }
            }
        }

        self.creation_order().map(drop)
    }

    /// Returns the entities in an order in which their tables can be created:
    /// each one after those that it references, and otherwise as registered.
    ///
    /// # Errors
    ///
    /// Fails with [`SchemaError::CircularReference`] if there is no such order.
    pub fn creation_order(&self) -> Result<Vec<&EntityDef>, SchemaError> {
        fn visit<'a>(
            schema: &'a Schema,
            entity: &'a EntityDef,
            path: &mut Vec<&'a str>,
            ordered: &mut Vec<&'a EntityDef>,
        ) -> Result<(), SchemaError> {
            let name = entity.logical_name();
            if ordered.iter().any(|done| done.logical_name() == name) {
                return Ok(());
            }
            if let Some(start) = path.iter().position(|visiting| *visiting == name) {
                let circle = path[start..].iter().chain([&name]);
                return Err(SchemaError::CircularReference(
                    circle.map(|&name| name.to_owned()).collect(),
                ));
            }

            path.push(name);
            for referenced in entity.referenced_entities() {
                if let Some(referenced) = schema.entity(referenced) {
                    visit(schema, referenced, path, ordered)?;
                }
            }
            path.pop();
            ordered.push(entity);
            Ok(())
        }

        let mut ordered = Vec::with_capacity(self.entities.len());
        for entity in &self.entities {
            visit(self, entity, &mut Vec::new(), &mut ordered)?;
        }
        Ok(ordered)
    }

    // ----- Accessors

    /// Looks up an entity by its logical name.
    ///
    /// Returns `None` when the entity is not registered.
    pub fn entity(&self, name: &str) -> Option<&EntityDef> {
        self.entities
            .iter()
            .find(|entity| entity.logical_name() == name)
    }

    /// Looks up an entity mutably by its logical name.
    ///
    /// Returns `None` when the entity is not registered.
    pub fn entity_mut(&mut self, name: &str) -> Option<&mut EntityDef> {
        self.entities
            .iter_mut()
            .find(|entity| entity.logical_name() == name)
    }

    /// Looks up an entity by its logical name.
    ///
    /// Returns [`SchemaError::EntityNotFound`] when the entity is missing.
    pub fn require_entity(&self, name: &str) -> Result<&EntityDef, SchemaError> {
        self.entity(name)
            .ok_or_else(|| SchemaError::EntityNotFound(name.to_owned()))
    }

    /// Looks up an entity mutably by its logical name.
    ///
    /// Returns [`SchemaError::EntityNotFound`] when the entity is missing.
    pub fn require_entity_mut(&mut self, name: &str) -> Result<&mut EntityDef, SchemaError> {
        self.entity_mut(name)
            .ok_or_else(|| SchemaError::EntityNotFound(name.to_owned()))
    }

    /// Returns all registered entities in registration order.
    pub fn entities(&self) -> &[EntityDef] {
        &self.entities
    }

    /// Returns all data steps in registration order.
    pub fn data_steps(&self) -> &[DataStep] {
        &self.data_steps
    }
}
