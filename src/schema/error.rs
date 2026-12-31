use thiserror::Error;

use super::Owner;

// -------------------- Schema Errors --------------------

/// Errors returned while building, extending or checking a schema.
#[derive(Clone, Debug, PartialEq, Eq, Error)]
#[non_exhaustive]
pub enum SchemaError {
    /// A name cannot be used as an identifier.
    #[error("invalid {kind} name '{name}': {reason}")]
    InvalidName {
        /// What the name was meant for, such as `table` or `column`.
        kind: &'static str,
        /// The rejected name.
        name: String,
        /// Why it was rejected.
        reason: &'static str,
    },

    /// An entity with the same logical name is already registered.
    #[error("entity '{0}' is already registered")]
    EntityAlreadyExists(String),

    /// Another entity already maps to the same database table.
    #[error("table '{table}' is already used by entity '{existing_entity}'")]
    TableConflict {
        /// The conflicting database table name.
        table: String,
        /// The logical name of the entity already using the table.
        existing_entity: String,
    },

    /// The requested entity is not registered.
    #[error("entity '{0}' is not registered")]
    EntityNotFound(String),

    /// The entity already has a field with the same logical name.
    #[error(
        "{owner} cannot add field '{field}' to entity '{entity}': {existing_owner} already \
         declared it"
    )]
    FieldAlreadyExists {
        /// The entity that already contains the field.
        entity: String,
        /// The conflicting logical field name.
        field: String,
        /// Who declared the field first.
        existing_owner: Owner,
        /// Who tried to declare it again.
        owner: Owner,
    },

    /// The entity already maps another field to the same database column.
    #[error(
        "{owner} cannot use column '{column}' of entity '{entity}': {existing_owner} already \
         uses it for field '{existing_field}'"
    )]
    ColumnConflict {
        /// The entity that already uses the column.
        entity: String,
        /// The conflicting database column name.
        column: String,
        /// The logical field already mapped to the column.
        existing_field: String,
        /// Who declared the existing field.
        existing_owner: Owner,
        /// Who tried to use the column again.
        owner: Owner,
    },

    /// The name of a field already means something else.
    #[error(
        "{owner} cannot add field '{field}' to entity '{entity}': the name is reserved, for \
         example because requests or responses already use it"
    )]
    ReservedName {
        /// The entity that reserves the name.
        entity: String,
        /// The reserved logical field name.
        field: String,
        /// Who tried to use it.
        owner: Owner,
    },

    /// The requested field does not exist on the entity.
    #[error("entity '{entity}' has no field named '{field}'")]
    FieldNotFound {
        /// The entity that was searched.
        entity: String,
        /// The logical field name that was not found.
        field: String,
    },

    /// A field is declared in a way that can never work.
    #[error("field '{field}' of entity '{entity}', declared by {owner}, {reason}")]
    InvalidField {
        /// The entity that contains the field.
        entity: String,
        /// The logical field name.
        field: String,
        /// Who declared the field.
        owner: Owner,
        /// What is wrong with it.
        reason: String,
    },

    /// An index is declared in a way that can never work.
    #[error("the index of entity '{entity}' over '{}' {reason}", .fields.join("', '"))]
    InvalidIndex {
        /// The entity that the index belongs to.
        entity: String,
        /// The logical names of its fields.
        fields: Vec<String>,
        /// What is wrong with it.
        reason: String,
    },

    /// Entities reference each other in a circle, so that none can be created
    /// first. An entity may reference itself.
    #[error("entities reference each other in a circle: '{}'", .0.join("' -> '"))]
    CircularReference(
        /// The logical names, which begin and end with the same one.
        Vec<String>,
    ),

    /// A type cannot be the known part of a request body.
    #[error(
        "`{0}` cannot be combined with additional fields: it has to be a struct with named \
         fields, without `#[serde(flatten)]`"
    )]
    UnsupportedInput(
        /// The name of the type.
        &'static str,
    ),

    /// Two data steps have the same identifier.
    #[error("data step '{0}' is already registered")]
    DataStepAlreadyExists(String),
}

// -------------------- Value Errors --------------------

/// Why a value was rejected.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum FieldErrorKind {
    /// No field with this name is registered.
    Unknown,
    /// The field is required, but has no value.
    Missing,
    /// Clients may not supply this field.
    ReadOnly,
    /// The value was rejected, for the given reason.
    Invalid(String),
}

/// A value that a [`FieldDef`](super::FieldDef) does not accept.
#[derive(Clone, Debug, PartialEq, Eq, Error)]
#[error("Field '{field}' {}", self.reason())]
pub struct FieldError {
    /// The logical field name.
    pub field: String,
    /// Why the value was rejected.
    pub kind: FieldErrorKind,
}

impl FieldError {
    /// Creates an error for `field`.
    pub fn new(field: impl Into<String>, kind: FieldErrorKind) -> Self {
        Self {
            field: field.into(),
            kind,
        }
    }

    /// A stable code that clients can match on.
    pub fn code(&self) -> &'static str {
        match self.kind {
            FieldErrorKind::Unknown => "FIELD_UNKNOWN",
            FieldErrorKind::Missing => "FIELD_REQUIRED",
            FieldErrorKind::ReadOnly => "FIELD_READ_ONLY",
            FieldErrorKind::Invalid(_) => "FIELD_INVALID",
        }
    }

    fn reason(&self) -> &str {
        match &self.kind {
            FieldErrorKind::Unknown => "is not known",
            FieldErrorKind::Missing => "is required",
            FieldErrorKind::ReadOnly => "cannot be set",
            FieldErrorKind::Invalid(reason) => reason,
        }
    }
}
