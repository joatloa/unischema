//! Checks additional fields on their way in, and filters them on their way out.

use serde_json::{Map, Value};

use crate::{EntityDef, FieldError, FieldErrorKind};

/// The values of additional fields, by logical name.
pub type AdditionalFields = Map<String, Value>;

// -------------------- Kinds --------------------

/// Whether a request creates a record or changes one: [`Create`] or [`Update`].
pub trait InputKind: sealed::Sealed + 'static {
    #[doc(hidden)]
    const IS_CREATE: bool;
}

/// The request creates a record. Fields that were not sent get their default,
/// and required ones without a default are missing.
#[derive(Clone, Copy, Debug)]
pub enum Create {}

/// The request changes a record. Only the fields that were sent matter.
#[derive(Clone, Copy, Debug)]
pub enum Update {}

impl InputKind for Create {
    const IS_CREATE: bool = true;
}

impl InputKind for Update {
    const IS_CREATE: bool = false;
}

pub(super) mod sealed {
    pub trait Sealed {}

    impl Sealed for super::Create {}
    impl Sealed for super::Update {}
}

// -------------------- Input --------------------

/// Checks values of additional fields that came from outside the server, and
/// returns the values to store.
///
/// [`Input`](super::Input) does this for a JSON body. Use this function for
/// other sources, such as the profile of a user at another service.
///
/// # Examples
///
/// ```
/// use serde_json::{Map, json};
/// use unischema::{
///     EntityDef, FieldDef, FieldType, Schema,
///     http::{Create, client_input},
/// };
///
/// let mut schema = Schema::new();
/// schema.register_entity(EntityDef::new("user", "users"))?;
/// let user = schema.require_entity_mut("user")?;
/// user.add_field(FieldDef::new("role", "role", FieldType::String).with_default_value("user"))?;
///
/// // The default is applied, but clients cannot choose the value.
/// assert_eq!(client_input::<Create>(user, Map::new())?["role"], "user");
/// let sent = Map::from_iter([("role".to_owned(), json!("admin"))]);
/// assert_eq!(client_input::<Create>(user, sent).unwrap_err().code(), "FIELD_READ_ONLY");
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
///
/// # Errors
///
/// Fails with the first field that does not exist, does not accept input or has
/// an invalid value. For [`Create`], it also fails if a required field is
/// missing.
pub fn client_input<K: InputKind>(
    entity: &EntityDef,
    supplied: AdditionalFields,
) -> Result<AdditionalFields, FieldError> {
    let registered = entity.additional_fields();
    let mut fields = AdditionalFields::new();

    // ----- Check Supplied Values
    for (name, value) in supplied {
        let Some(field) = registered.iter().find(|field| field.logical_name() == name) else {
            return Err(FieldError::new(name, FieldErrorKind::Unknown));
        };
        if !field.is_input() {
            return Err(FieldError::new(name, FieldErrorKind::ReadOnly));
        }
        fields.insert(name, field.check(value)?);
    }

    // ----- Complete a New Record
    if K::IS_CREATE {
        for field in registered {
            let name = field.logical_name();
            if fields.contains_key(name) {
                continue;
            }
            match field.default_value() {
                Some(value) => {
                    fields.insert(name.to_owned(), field.check(value)?);
                }
                None if field.is_required() => {
                    return Err(FieldError::new(name, FieldErrorKind::Missing));
                }
                None => {}
            }
        }
    }

    Ok(fields)
}

// -------------------- Output --------------------

/// Keeps the additional fields that responses include. Fields without a value
/// are `null`, as they are after the record is read back.
///
/// Flatten the result into the response, and see
/// [`AdditionalFieldsOf`](super::AdditionalFieldsOf) for how to document it.
pub fn returned_fields(entity: &EntityDef, fields: &AdditionalFields) -> AdditionalFields {
    entity
        .additional_fields()
        .iter()
        .filter(|field| field.is_returned())
        .map(|field| {
            let name = field.logical_name();
            let value = fields.get(name).cloned().unwrap_or_default();
            (name.to_owned(), value)
        })
        .collect()
}
