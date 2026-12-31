use std::{fmt, sync::Arc};

use chrono::DateTime;
use serde_json::Value;

use super::{FieldError, FieldErrorKind, Owner};

/// The length of an ID, which is that of a UUID.
const ID_LENGTH: u32 = 36;

/// The length of an indexed string that does not set one.
const INDEXED_LENGTH: u32 = 255;

/// The longest string that MySQL can index.
const MAX_INDEXED_LENGTH: u32 = 768;

/// The longest `VARCHAR` that MySQL accepts.
const MAX_LENGTH: u32 = 16_383;

// -------------------- Field Type --------------------

/// What kind of value a field has.
///
/// This is the type that the application works with. The type of the column
/// follows from it, and differs between databases.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(
    feature = "migrate",
    derive(serde::Serialize, serde::Deserialize),
    serde(rename_all = "camelCase")
)]
#[non_exhaustive]
pub enum FieldType {
    /// The ID of a row, as text of up to 36 characters, such as a UUID.
    ///
    /// It identifies a row of its own entity, or of another one if the field
    /// [references](FieldDef::with_references) it.
    Id,
    /// UTF-8 text.
    String,
    /// Signed integral number.
    Integer,
    /// Floating-point number.
    Float,
    /// Boolean value.
    Boolean,
    /// Date and time value, as an RFC 3339 string.
    DateTime,
    /// Structured JSON value.
    Json,
    /// Raw byte sequence, as an array of integers from 0 to 255.
    Bytes,
}

impl FieldType {
    /// Checks that `value`, which is not `null`, has this type. Fails with a
    /// phrase that continues "the field ...".
    fn check(self, value: &Value) -> Result<(), &'static str> {
        let (matches, expected) = match self {
            Self::Id | Self::String => (value.is_string(), "must be a string"),
            Self::Integer => (value.is_i64(), "must be a 64-bit integer"),
            Self::Float => (value.is_number(), "must be a number"),
            Self::Boolean => (value.is_boolean(), "must be a boolean"),
            Self::DateTime => (
                value
                    .as_str()
                    .is_some_and(|text| DateTime::parse_from_rfc3339(text).is_ok()),
                "must be an RFC 3339 date-time",
            ),
            Self::Json => (true, ""),
            Self::Bytes => (
                value.as_array().is_some_and(|items| {
                    items
                        .iter()
                        .all(|item| item.as_u64().is_some_and(|byte| byte <= 255))
                }),
                "must be an array of integers from 0 to 255",
            ),
        };

        if matches { Ok(()) } else { Err(expected) }
    }
}

// -------------------- Reference --------------------

/// What happens to a row when the row that it references is deleted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(
    feature = "migrate",
    derive(serde::Serialize, serde::Deserialize),
    serde(rename_all = "camelCase")
)]
#[non_exhaustive]
pub enum OnDelete {
    /// The row is deleted too.
    Cascade,
    /// The reference becomes `NULL`. The field has to be optional.
    SetNull,
    /// The other row cannot be deleted.
    Restrict,
}

/// A reference to a row of an entity, by its ID.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Reference {
    /// The logical name of the referenced entity.
    pub entity: String,
    /// What happens when the referenced row is deleted.
    pub on_delete: OnDelete,
}

// -------------------- Field Functions --------------------

type Generator = Arc<dyn Fn() -> Value + Send + Sync>;
type Validator = Arc<dyn Fn(Value) -> Result<Value, String> + Send + Sync>;

/// The default applied by the application.
#[derive(Clone)]
enum FieldDefault {
    Value(Value),
    Generated(Generator),
}

impl fmt::Debug for FieldDefault {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Value(value) => value.fmt(formatter),
            Self::Generated(_) => formatter.write_str("<generated>"),
        }
    }
}

impl PartialEq for FieldDefault {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Value(left), Self::Value(right)) => left == right,
            // Closures cannot be compared, only shared.
            (Self::Generated(left), Self::Generated(right)) => Arc::ptr_eq(left, right),
            _ => false,
        }
    }
}

// -------------------- Field --------------------

/// A logical field and the database column it maps to.
///
/// The logical name is what code uses; the column name is what is used in SQL.
/// The two are independent.
///
/// Application properties describe how the field is handled: whether it is
/// required, has a default, accepts client input and is included in responses.
/// Database properties describe the column: its length, its indexes and what it
/// references.
///
/// # Examples
///
/// ```
/// use unischema::{FieldDef, FieldType};
///
/// let field = FieldDef::new("bio", "biography", FieldType::String)
///     .with_required(false)
///     .with_input(true)
///     .with_returned(true);
///
/// assert_eq!(field.logical_name(), "bio");
/// assert_eq!(field.column_name(), "biography");
/// assert_eq!(field.field_type(), FieldType::String);
/// ```
#[derive(Clone)]
pub struct FieldDef {
    logical_name: String,
    column_name: String,
    field_type: FieldType,
    owner: Owner,

    // ----- Application properties
    required: bool,
    default: Option<FieldDefault>,
    input: bool,
    returned: bool,
    allowed_values: Option<Vec<String>>,
    validator: Option<Validator>,

    // ----- Database properties
    max_length: Option<u32>,
    references: Option<Reference>,
    unique: bool,
    index: bool,
}

impl fmt::Debug for FieldDef {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("FieldDef")
            .field("logical_name", &self.logical_name)
            .field("column_name", &self.column_name)
            .field("field_type", &self.field_type)
            .field("owner", &self.owner)
            .field("required", &self.required)
            .field("default", &self.default)
            .field("input", &self.input)
            .field("returned", &self.returned)
            .field("allowed_values", &self.allowed_values)
            .field("validator", &self.validator.as_ref().map(|_| "<function>"))
            .field("max_length", &self.max_length)
            .field("references", &self.references)
            .field("unique", &self.unique)
            .field("index", &self.index)
            .finish()
    }
}

impl PartialEq for FieldDef {
    /// Compares every property. Validators and generated defaults are equal
    /// only if they are the same shared closure.
    fn eq(&self, other: &Self) -> bool {
        let same_validator = match (&self.validator, &other.validator) {
            (Some(left), Some(right)) => Arc::ptr_eq(left, right),
            (None, None) => true,
            _ => false,
        };

        same_validator
            && self.logical_name == other.logical_name
            && self.column_name == other.column_name
            && self.field_type == other.field_type
            && self.owner == other.owner
            && self.required == other.required
            && self.default == other.default
            && self.input == other.input
            && self.returned == other.returned
            && self.allowed_values == other.allowed_values
            && self.max_length == other.max_length
            && self.references == other.references
            && self.unique == other.unique
            && self.index == other.index
    }
}

impl FieldDef {
    // ----- Construction

    /// Creates a field with the specified application-level type.
    ///
    /// Fields are required and returned in responses by default. They do
    /// **not** accept client input until [`with_input`](Self::with_input)
    /// says so.
    pub fn new(name: impl Into<String>, column: impl Into<String>, field_type: FieldType) -> Self {
        Self {
            logical_name: name.into(),
            column_name: column.into(),
            field_type,
            owner: Owner::default(),

            required: true,
            default: None,
            input: false,
            returned: true,
            allowed_values: None,
            validator: None,

            max_length: None,
            references: None,
            unique: false,
            index: false,
        }
    }

    // ----- Builder

    /// Sets the database column.
    #[must_use]
    pub fn with_column_name(mut self, column: impl Into<String>) -> Self {
        self.column_name = column.into();
        self
    }

    /// Sets who declares the field, instead of whoever registers it.
    #[must_use]
    pub fn with_owner(mut self, owner: impl Into<Owner>) -> Self {
        self.owner = owner.into();
        self
    }

    /// Sets whether the application requires a value for this field.
    ///
    /// The column of a required field only becomes `NOT NULL` together with its
    /// table. If the field is added later, the column accepts `NULL`, because
    /// SQLite cannot add another one to a table with rows.
    #[must_use]
    pub fn with_required(mut self, required: bool) -> Self {
        self.required = required;
        self
    }

    /// Sets the default applied by the application.
    ///
    /// This is the application-level fallback value, not a database column
    /// default. [`check_definition`](Self::check_definition) reports a value
    /// that is not assignable to the field's [`FieldType`].
    #[must_use]
    pub fn with_default_value(mut self, value: impl Into<Value>) -> Self {
        self.default = Some(FieldDefault::Value(value.into()));
        self
    }

    /// Computes the default for each new record, such as a timestamp or a
    /// random code.
    #[must_use]
    pub fn with_generated_default(
        mut self,
        generate: impl Fn() -> Value + Send + Sync + 'static,
    ) -> Self {
        self.default = Some(FieldDefault::Generated(Arc::new(generate)));
        self
    }

    /// Sets whether clients may supply this field as input.
    #[must_use]
    pub fn with_input(mut self, input: bool) -> Self {
        self.input = input;
        self
    }

    /// Sets whether this field is included in application responses.
    ///
    /// Server code can read the field either way.
    #[must_use]
    pub fn with_returned(mut self, returned: bool) -> Self {
        self.returned = returned;
        self
    }

    /// Accepts only these strings.
    #[must_use]
    pub fn with_allowed_values(
        mut self,
        values: impl IntoIterator<Item = impl Into<String>>,
    ) -> Self {
        self.allowed_values = Some(values.into_iter().map(Into::into).collect());
        self
    }

    /// Validates and normalizes every value before it is written, whether it
    /// comes from a client or from server code.
    ///
    /// Return the value to store, or a phrase that continues "the field ...",
    /// such as `must not be empty`. Clients see that phrase. The function is
    /// not called for `null`, and it may be called more than once for one
    /// write, so it must accept its own output unchanged.
    #[must_use]
    pub fn with_validator(
        mut self,
        validate: impl Fn(Value) -> Result<Value, String> + Send + Sync + 'static,
    ) -> Self {
        self.validator = Some(Arc::new(validate));
        self
    }

    /// Limits a string to this many characters, which are checked and become
    /// the length of the column.
    ///
    /// An indexed string has a limit of 255 characters without this, because
    /// MySQL cannot index longer ones by default.
    #[must_use]
    pub fn with_max_length(mut self, characters: u32) -> Self {
        self.max_length = Some(characters);
        self
    }

    /// Declares that the field, of type [`FieldType::Id`], holds the ID of a row
    /// of `entity`.
    ///
    /// The database enforces it. Add an [index](Self::with_index) if rows are
    /// looked up by it, or if referenced rows are deleted: only MySQL creates
    /// one on its own.
    #[must_use]
    pub fn with_references(mut self, entity: impl Into<String>, on_delete: OnDelete) -> Self {
        self.references = Some(Reference {
            entity: entity.into(),
            on_delete,
        });
        self
    }

    /// Declares that the column has a unique index.
    #[must_use]
    pub fn with_unique(mut self, unique: bool) -> Self {
        self.unique = unique;
        self
    }

    /// Declares that the column has an index.
    #[must_use]
    pub fn with_index(mut self, index: bool) -> Self {
        self.index = index;
        self
    }

    /// Sets the owner, unless the field already has one.
    pub(super) fn assign_owner(&mut self, owner: &Owner) {
        self.owner.assign(owner);
    }

    /// Gives a string the limit of an indexed one, unless it has a limit.
    pub(super) fn limit_length(&mut self) {
        if self.field_type == FieldType::String {
            self.max_length.get_or_insert(INDEXED_LENGTH);
        }
    }

    /// How much of an index the field takes up in MySQL, where a character has
    /// up to 4 bytes. `None` if it cannot be indexed.
    pub(super) fn index_bytes(&self) -> Option<u32> {
        match self.field_type {
            FieldType::Json | FieldType::Bytes => None,
            FieldType::Id => Some(ID_LENGTH * 4),
            FieldType::String => Some(self.max_length.unwrap_or(INDEXED_LENGTH).saturating_mul(4)),
            _ => Some(8),
        }
    }

    // ----- Values

    /// Validates a value for this field and returns the value to store.
    ///
    /// `null` is accepted only if the field is not required.
    ///
    /// # Errors
    ///
    /// Fails with [`FieldErrorKind::Invalid`] if the type is wrong, the value is
    /// too long or not allowed, or the validator rejects it.
    pub fn check(&self, value: Value) -> Result<Value, FieldError> {
        let invalid =
            |reason: String| FieldError::new(&self.logical_name, FieldErrorKind::Invalid(reason));

        if value.is_null() {
            return if self.required {
                Err(invalid("cannot be null".to_owned()))
            } else {
                Ok(value)
            };
        }

        self.check_type(&value).map_err(invalid)?;
        let Some(validate) = &self.validator else {
            return Ok(value);
        };

        // The validator may have changed the value, or its type.
        let value = validate(value).map_err(invalid)?;
        if !value.is_null() {
            self.check_type(&value).map_err(invalid)?;
        } else if self.required {
            return Err(invalid("cannot be null".to_owned()));
        }
        Ok(value)
    }

    fn check_type(&self, value: &Value) -> Result<(), String> {
        self.field_type.check(value)?;

        if let Some(limit) = self.max_length()
            && let Some(text) = value.as_str()
            && text.chars().nth(limit as usize).is_some()
        {
            return Err(format!("must not be longer than {limit} characters"));
        }
        if let Some(allowed) = &self.allowed_values
            && !value
                .as_str()
                .is_some_and(|value| allowed.iter().any(|allowed| allowed == value))
        {
            return Err(format!("must be one of: {}", allowed.join(", ")));
        }

        Ok(())
    }

    /// Checks that the definition itself makes sense: the default is a value
    /// the field accepts, only string fields list allowed values or have a
    /// length, and the database can store, index and reference it.
    ///
    /// # Errors
    ///
    /// Fails with a phrase that continues "the field ...".
    pub fn check_definition(&self) -> Result<(), String> {
        if self.allowed_values.is_some() && self.field_type != FieldType::String {
            return Err("lists allowed values but is not a string".to_owned());
        }
        self.check_column().map_err(str::to_owned)?;
        if let Some(FieldDefault::Value(value)) = &self.default {
            self.check(value.clone())
                .map_err(|error| format!("has a default that is not accepted: {error}"))?;
        }

        Ok(())
    }

    /// The part of [`check_definition`](Self::check_definition) that is about
    /// the database.
    fn check_column(&self) -> Result<(), &'static str> {
        // ----- Length
        if let Some(length) = self.max_length {
            if self.field_type != FieldType::String {
                return Err("has a maximum length but is not a string");
            }
            if !(1..=MAX_LENGTH).contains(&length) {
                return Err("has a maximum length that is not between 1 and 16383");
            }
            if self.is_indexed() && length > MAX_INDEXED_LENGTH {
                return Err("is indexed, which MySQL can only do for up to 768 characters");
            }
        }

        // ----- Index
        if self.is_indexed() && self.index_bytes().is_none() {
            return Err("is indexed, which MySQL cannot do for JSON and bytes");
        }

        // ----- Reference
        match &self.references {
            Some(_) if self.field_type != FieldType::Id => {
                Err("references an entity, so its type has to be `Id`")
            }
            Some(reference) if self.required && reference.on_delete == OnDelete::SetNull => {
                Err("becomes `NULL` when the referenced row is deleted, so it cannot be required")
            }
            None if self.is_id() && !self.required => Err("is an ID, so it cannot be optional"),
            _ => Ok(()),
        }
    }

    // ----- Accessors

    /// Returns the logical field name.
    pub fn logical_name(&self) -> &str {
        &self.logical_name
    }

    /// Returns the actual database column name.
    pub fn column_name(&self) -> &str {
        &self.column_name
    }

    /// Returns the application's expected value type.
    pub fn field_type(&self) -> FieldType {
        self.field_type
    }

    /// Returns who declared the field.
    pub fn owner(&self) -> &Owner {
        &self.owner
    }

    /// Returns whether the application requires a value for this field.
    pub fn is_required(&self) -> bool {
        self.required
    }

    /// Returns the application default for one new record, if one is
    /// configured. A generated default is computed on each call.
    ///
    /// `None` means the application defines no default; it is independent of
    /// whether the field is [required](Self::is_required).
    pub fn default_value(&self) -> Option<Value> {
        self.default.as_ref().map(|default| match default {
            FieldDefault::Value(value) => value.clone(),
            FieldDefault::Generated(generate) => generate(),
        })
    }

    /// Returns whether the application defines a default.
    pub fn has_default(&self) -> bool {
        self.default.is_some()
    }

    /// Returns the default if it is the same for every record.
    pub fn fixed_default(&self) -> Option<&Value> {
        match &self.default {
            Some(FieldDefault::Value(value)) => Some(value),
            _ => None,
        }
    }

    /// Returns whether clients may supply this field as input.
    pub fn is_input(&self) -> bool {
        self.input
    }

    /// Returns whether this field is included in application responses.
    pub fn is_returned(&self) -> bool {
        self.returned
    }

    /// Returns the accepted strings, if they are limited.
    pub fn allowed_values(&self) -> Option<&[String]> {
        self.allowed_values.as_deref()
    }

    /// Returns how many characters a string or an ID can have, if there is a
    /// limit.
    pub fn max_length(&self) -> Option<u32> {
        match self.field_type {
            FieldType::Id => Some(ID_LENGTH),
            FieldType::String if self.is_indexed() => self.max_length.or(Some(INDEXED_LENGTH)),
            _ => self.max_length,
        }
    }

    /// Returns whether the field identifies a row of its own entity: it is of
    /// type [`FieldType::Id`] and references nothing.
    pub fn is_id(&self) -> bool {
        self.field_type == FieldType::Id && self.references.is_none()
    }

    /// Returns what the field references, if anything.
    pub fn references(&self) -> Option<&Reference> {
        self.references.as_ref()
    }

    /// Returns whether the column is declared to have a unique index.
    pub fn is_unique(&self) -> bool {
        self.unique
    }

    /// Returns whether the column is declared to have an index. A unique index
    /// is an index too.
    pub fn is_indexed(&self) -> bool {
        self.index || self.unique
    }
}
