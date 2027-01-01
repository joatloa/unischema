use std::fmt;

use chrono::{DateTime, Utc};
use unidatabase::{DecodeError, FromValue, Value};
use uniquery::node::SqlValue;
use uuid::Uuid;

use crate::{FieldType, values::timestamp};

// -------------------- Field Value --------------------

/// A Rust type that a column can hold.
///
/// Implement [`Stored`] for types of your own.
pub trait FieldValue: Sized + Send + Sync {
    /// The type of the field.
    const TYPE: FieldType;

    /// Whether the field is optional.
    const OPTIONAL: bool = false;

    /// Converts the value for the database.
    fn to_sql(&self) -> SqlValue;

    /// Converts a value from the database.
    ///
    /// # Errors
    ///
    /// Fails if the value does not have this type.
    fn from_sql(value: Value) -> Result<Self, DecodeError>;
}

/// Whether a type is stored as text. The derive macro checks IDs with it.
#[doc(hidden)]
pub const fn is_text<T: FieldValue>() -> bool {
    matches!(T::TYPE, FieldType::Id | FieldType::String)
}

macro_rules! field_values {
    ($($Type:ty => $kind:ident, |$value:ident| $sql:expr;)+) => {
        $(
            impl FieldValue for $Type {
                const TYPE: FieldType = FieldType::$kind;

                fn to_sql(&self) -> SqlValue {
                    let $value = self;
                    $sql
                }

                fn from_sql(value: Value) -> Result<Self, DecodeError> {
                    Self::from_value(value)
                }
            }
        )+
    };
}

field_values! {
    bool => Boolean, |value| SqlValue::Bool(*value);
    i32 => Integer, |value| SqlValue::Int((*value).into());
    i64 => Integer, |value| SqlValue::Int(*value);
    u32 => Integer, |value| SqlValue::Int((*value).into());
    f64 => Float, |value| SqlValue::Float(*value);
    DateTime<Utc> => DateTime, |value| timestamp(*value);
    serde_json::Value => Json, |value| SqlValue::Json(value.clone());
    Vec<u8> => Bytes, |value| SqlValue::Bytes(value.clone());
    Uuid => Id, |value| SqlValue::Text(value.to_string());
}

impl FieldValue for String {
    const TYPE: FieldType = FieldType::String;

    fn to_sql(&self) -> SqlValue {
        SqlValue::Text(self.clone())
    }

    /// MySQL returns text with a binary collation as bytes.
    fn from_sql(value: Value) -> Result<Self, DecodeError> {
        match value {
            Value::Bytes(bytes) => {
                Self::from_utf8(bytes).map_err(|error| DecodeError::new(error.to_string()))
            }
            value => Self::from_value(value),
        }
    }
}

impl<T: FieldValue> FieldValue for Option<T> {
    const TYPE: FieldType = T::TYPE;
    const OPTIONAL: bool = true;

    fn to_sql(&self) -> SqlValue {
        self.as_ref().map_or(SqlValue::Null, T::to_sql)
    }

    fn from_sql(value: Value) -> Result<Self, DecodeError> {
        if value.is_null() {
            Ok(None)
        } else {
            T::from_sql(value).map(Some)
        }
    }
}

// -------------------- Stored --------------------

/// A type that is stored as another one, such as an enum as text.
///
/// ```
/// use unischema::rows::Stored;
///
/// #[derive(Clone)]
/// enum Status {
///     Draft,
///     Published,
/// }
///
/// impl Stored for Status {
///     type As = String;
/// }
///
/// impl From<Status> for String {
///     fn from(status: Status) -> Self {
///         match status {
///             Status::Draft => "draft".to_owned(),
///             Status::Published => "published".to_owned(),
///         }
///     }
/// }
///
/// impl TryFrom<String> for Status {
///     type Error = String;
///
///     fn try_from(text: String) -> Result<Self, String> {
///         match text.as_str() {
///             "draft" => Ok(Self::Draft),
///             "published" => Ok(Self::Published),
///             other => Err(format!("unknown status '{other}'")),
///         }
///     }
/// }
/// ```
pub trait Stored:
    Clone + Into<Self::As> + TryFrom<Self::As, Error: fmt::Display> + Send + Sync
{
    /// The type of the column.
    type As: FieldValue;
}

impl<T: Stored> FieldValue for T {
    const TYPE: FieldType = <T::As as FieldValue>::TYPE;
    const OPTIONAL: bool = <T::As as FieldValue>::OPTIONAL;

    fn to_sql(&self) -> SqlValue {
        let stored: T::As = self.clone().into();
        stored.to_sql()
    }

    fn from_sql(value: Value) -> Result<Self, DecodeError> {
        Self::try_from(T::As::from_sql(value)?).map_err(|error| DecodeError::new(error.to_string()))
    }
}
