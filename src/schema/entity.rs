use std::collections::HashSet;

use super::{
    FieldDef, Owner, SchemaError,
    name::{same_name, validate_name},
};

/// The longest index key that MySQL accepts.
const MAX_INDEX_BYTES: u32 = 3072;

// -------------------- Index --------------------

/// An index over one or more fields of an entity.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub struct IndexDef {
    /// The logical names of the fields, in the order of the index.
    pub fields: Vec<String>,
    /// Whether no two rows can have the same values.
    pub unique: bool,
}

// -------------------- Entity --------------------

/// Names an entity by a type, for code that has no value of it.
///
/// ```
/// use unischema::EntityName;
///
/// struct User;
///
/// impl EntityName for User {
///     const NAME: &'static str = "user";
/// }
/// ```
pub trait EntityName: 'static {
    /// The logical name of the entity.
    const NAME: &'static str;
}

/// A logical entity and the database table it maps to.
///
/// The logical name is what code uses; the table name is what is used in SQL.
///
/// Fields can only be added through [`add_field`](Self::add_field) or
/// [`with_field`](Self::with_field), which keep logical names and database
/// columns unique within the entity.
///
/// # Examples
///
/// ```
/// use unischema::{EntityDef, FieldDef, FieldType, OnDelete};
///
/// let note = EntityDef::new("note", "notes")
///     .with_field(FieldDef::new("id", "id", FieldType::Id))?
///     .with_field(
///         FieldDef::new("authorId", "author_id", FieldType::Id)
///             .with_references("user", OnDelete::Cascade),
///     )?
///     .with_field(FieldDef::new("slug", "slug", FieldType::String).with_max_length(80))?
///     .with_unique_index(["authorId", "slug"])?;
///
/// assert_eq!(note.id_field().unwrap().column_name(), "id");
/// assert_eq!(note.column_name("authorId"), Some("author_id"));
/// # Ok::<(), unischema::SchemaError>(())
/// ```
#[derive(Clone, Debug, PartialEq)]
pub struct EntityDef {
    logical_name: String,
    table_name: String,
    owner: Owner,
    fields: Vec<FieldDef>,

    /// How many of the fields were there when the entity was registered.
    own_fields: Option<usize>,

    /// The indexes over several fields.
    indexes: Vec<IndexDef>,

    /// Names that no further field can have, in lower case.
    reserved_names: HashSet<String>,

    /// Who owns fields that do not name an owner themselves.
    registrant: Owner,
}

impl EntityDef {
    // ----- Construction

    /// Creates an entity with a logical name and its database table name.
    pub fn new(name: impl Into<String>, table: impl Into<String>) -> Self {
        Self {
            logical_name: name.into(),
            table_name: table.into(),
            owner: Owner::default(),
            fields: Vec::new(),
            own_fields: None,
            indexes: Vec::new(),
            reserved_names: HashSet::new(),
            registrant: Owner::default(),
        }
    }

    // ----- Builder

    /// Sets who declares the entity, instead of whoever registers it.
    #[must_use]
    pub fn with_owner(mut self, owner: impl Into<Owner>) -> Self {
        self.owner = owner.into();
        self
    }

    /// Builder-style version of [`add_field`](Self::add_field).
    ///
    /// # Errors
    ///
    /// As [`add_field`](Self::add_field).
    pub fn with_field(mut self, field: FieldDef) -> Result<Self, SchemaError> {
        self.add_field(field)?;
        Ok(self)
    }

    /// Builder-style version of [`add_index`](Self::add_index).
    ///
    /// # Errors
    ///
    /// As [`add_index`](Self::add_index).
    pub fn with_index(
        mut self,
        fields: impl IntoIterator<Item = impl Into<String>>,
    ) -> Result<Self, SchemaError> {
        self.add_index(fields, false)?;
        Ok(self)
    }

    /// Like [`with_index`](Self::with_index), for an index that also keeps two
    /// rows from having the same values.
    ///
    /// # Errors
    ///
    /// As [`add_index`](Self::add_index).
    pub fn with_unique_index(
        mut self,
        fields: impl IntoIterator<Item = impl Into<String>>,
    ) -> Result<Self, SchemaError> {
        self.add_index(fields, true)?;
        Ok(self)
    }

    /// Keeps fields that are added from now on from having one of these logical
    /// names, regardless of case.
    ///
    /// Use it for names that already mean something else where the fields end
    /// up, such as the keys of a JSON body.
    #[must_use]
    pub fn with_reserved_names(mut self, names: impl IntoIterator<Item = impl AsRef<str>>) -> Self {
        self.reserved_names
            .extend(names.into_iter().map(|name| name.as_ref().to_lowercase()));
        self
    }

    // ----- Extension

    /// Adds a field to the entity.
    ///
    /// Columns are compared without regard to case, as MySQL and SQLite do.
    ///
    /// # Errors
    ///
    /// Fails without modifying the entity if a name is invalid or reserved, if
    /// another field already uses the same logical name or database column, or
    /// if the entity already has an ID and this is another one.
    pub fn add_field(&mut self, mut field: FieldDef) -> Result<(), SchemaError> {
        validate_name("field", field.logical_name())?;
        validate_name("column", field.column_name())?;
        field.assign_owner(&self.registrant);

        // ----- Logical Name
        if let Some(existing) = self.field(field.logical_name()) {
            return Err(SchemaError::FieldAlreadyExists {
                entity: self.logical_name.clone(),
                field: field.logical_name().to_owned(),
                existing_owner: existing.owner().clone(),
                owner: field.owner().clone(),
            });
        }
        if self
            .reserved_names
            .contains(&field.logical_name().to_lowercase())
        {
            return Err(SchemaError::ReservedName {
                entity: self.logical_name.clone(),
                field: field.logical_name().to_owned(),
                owner: field.owner().clone(),
            });
        }

        // ----- Column
        if let Some(existing) = self
            .fields
            .iter()
            .find(|existing| same_name(existing.column_name(), field.column_name()))
        {
            return Err(SchemaError::ColumnConflict {
                entity: self.logical_name.clone(),
                column: field.column_name().to_owned(),
                existing_field: existing.logical_name().to_owned(),
                existing_owner: existing.owner().clone(),
                owner: field.owner().clone(),
            });
        }

        // ----- ID
        if field.is_id()
            && let Some(existing) = self.id_field()
        {
            let reason = format!(
                "is a second ID, next to '{}'. If it is the ID of another entity, say which one \
                 it references",
                existing.logical_name()
            );
            return Err(self.invalid_field(&field, reason));
        }

        self.fields.push(field);
        Ok(())
    }

    /// Adds an index over several fields. For a single one, use
    /// [`FieldDef::with_index`] or [`FieldDef::with_unique`].
    ///
    /// Strings without a maximum length get one of 255 characters, because
    /// MySQL cannot index them otherwise.
    ///
    /// # Errors
    ///
    /// Fails without modifying the entity if there are no fields, if one does
    /// not exist, is named twice or cannot be indexed, or if they are too long
    /// together.
    pub fn add_index(
        &mut self,
        fields: impl IntoIterator<Item = impl Into<String>>,
        unique: bool,
    ) -> Result<(), SchemaError> {
        let fields: Vec<String> = fields.into_iter().map(Into::into).collect();
        let invalid = |reason: &str| SchemaError::InvalidIndex {
            entity: self.logical_name.clone(),
            fields: fields.clone(),
            reason: reason.to_owned(),
        };

        // ----- Check Fields
        if fields.is_empty() {
            return Err(invalid("has no fields"));
        }
        let mut bytes = 0;
        for (position, name) in fields.iter().enumerate() {
            let field = self.field(name).ok_or_else(|| SchemaError::FieldNotFound {
                entity: self.logical_name.clone(),
                field: name.clone(),
            })?;
            if fields[..position].contains(name) {
                return Err(invalid("names a field twice"));
            }
            bytes += field
                .index_bytes()
                .ok_or_else(|| invalid("contains JSON or bytes, which MySQL cannot index"))?;
        }
        if bytes > MAX_INDEX_BYTES {
            return Err(invalid(
                "is too long for MySQL. Limit its strings with `with_max_length`, to 768 \
                 characters together",
            ));
        }

        // ----- Add Index
        for field in &mut self.fields {
            if fields.iter().any(|name| name == field.logical_name()) {
                field.limit_length();
            }
        }
        let index = IndexDef { fields, unique };
        if !self.indexes.contains(&index) {
            self.indexes.push(index);
        }

        Ok(())
    }

    /// Makes `registrant` the owner of fields added from now on, and of
    /// everything that has no owner yet.
    pub(super) fn set_registrant(&mut self, registrant: &Owner) {
        self.registrant = registrant.clone();
        self.owner.assign(registrant);
        for field in &mut self.fields {
            field.assign_owner(registrant);
        }
    }

    /// Makes every field that is added from now on an additional one.
    pub(super) fn complete(&mut self) {
        self.own_fields = Some(self.fields.len());
    }

    /// The same entity with another table, and with every field changed by
    /// `change`, which keeps the logical names.
    pub(super) fn renamed(
        &self,
        table: &str,
        change: impl Fn(FieldDef) -> FieldDef,
    ) -> Result<Self, SchemaError> {
        // The names are reserved last, because they do not apply to the fields
        // that are already there.
        let mut renamed = Self {
            table_name: table.to_owned(),
            fields: Vec::new(),
            reserved_names: HashSet::new(),
            ..self.clone()
        };
        for field in &self.fields {
            renamed.add_field(change(field.clone()))?;
        }
        renamed.reserved_names.clone_from(&self.reserved_names);

        Ok(renamed)
    }

    pub(crate) fn invalid_field(&self, field: &FieldDef, reason: String) -> SchemaError {
        SchemaError::InvalidField {
            entity: self.logical_name.clone(),
            field: field.logical_name().to_owned(),
            owner: field.owner().clone(),
            reason,
        }
    }

    // ----- Accessors

    /// Returns the logical entity name.
    pub fn logical_name(&self) -> &str {
        &self.logical_name
    }

    /// Returns the actual database table name.
    pub fn table_name(&self) -> &str {
        &self.table_name
    }

    /// Returns who declared the entity.
    pub fn owner(&self) -> &Owner {
        &self.owner
    }

    /// Returns the entity's fields in registration order.
    pub fn fields(&self) -> &[FieldDef] {
        &self.fields
    }

    /// Returns the fields that were added after the entity was registered, by
    /// the application or by plugins.
    ///
    /// Whoever registered the entity does not know them, so they have to be
    /// handled at run time. An entity that is not registered has none.
    pub fn additional_fields(&self) -> &[FieldDef] {
        let own_fields = self.own_fields.unwrap_or(self.fields.len());

        &self.fields[own_fields..]
    }

    /// Looks up a field by its logical name.
    ///
    /// Returns `None` when the field does not exist.
    pub fn field(&self, name: &str) -> Option<&FieldDef> {
        self.fields
            .iter()
            .find(|field| field.logical_name() == name)
    }

    /// Returns the field that identifies a row: the one of type
    /// [`FieldType::Id`](super::FieldType::Id) that does not reference another entity.
    pub fn id_field(&self) -> Option<&FieldDef> {
        self.fields.iter().find(|field| field.is_id())
    }

    /// Returns the database column mapped to a logical field name.
    ///
    /// Returns `None` when the logical field does not exist.
    pub fn column_name(&self, name: &str) -> Option<&str> {
        self.field(name).map(FieldDef::column_name)
    }

    /// Returns whether a field with the given logical name exists.
    pub fn has_field(&self, name: &str) -> bool {
        self.field(name).is_some()
    }

    /// Returns every index: those of single fields first, then those over
    /// several. The ID is not listed, although databases index it too.
    pub fn indexes(&self) -> Vec<IndexDef> {
        let mut indexes: Vec<IndexDef> = self
            .fields
            .iter()
            .filter(|field| field.is_indexed() && !field.is_id())
            .map(|field| IndexDef {
                fields: vec![field.logical_name().to_owned()],
                unique: field.is_unique(),
            })
            .collect();

        for index in &self.indexes {
            // A unique index over the same fields does the same and more.
            let covered = indexes
                .iter()
                .chain(&self.indexes)
                .any(|other| other.fields == index.fields && other.unique && !index.unique);
            if !covered && !indexes.contains(index) {
                indexes.push(index.clone());
            }
        }

        indexes
    }

    /// Returns the entities that this one references, without itself.
    pub(super) fn referenced_entities(&self) -> impl Iterator<Item = &str> {
        self.fields
            .iter()
            .filter_map(FieldDef::references)
            .map(|reference| reference.entity.as_str())
            .filter(|entity| *entity != self.logical_name)
    }
}
