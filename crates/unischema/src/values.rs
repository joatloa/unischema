//! Conversions between the values of fields and those of the database.

use chrono::{DateTime, SubsecRound, Utc};
use serde_json::Value;
use uniquery::node::SqlValue;

use crate::FieldType;

/// Converts a time into what the databases keep: microseconds, in UTC.
pub(crate) fn timestamp(time: DateTime<Utc>) -> SqlValue {
    SqlValue::Timestamp(time.trunc_subsecs(6).naive_utc())
}

/// Converts the JSON value of a field into the value that a row has.
///
/// Returns `None` if the value does not have the type of the field.
pub(crate) fn to_sql(value: &Value, field_type: FieldType) -> Option<SqlValue> {
    Some(match field_type {
        FieldType::Id | FieldType::String => SqlValue::Text(value.as_str()?.to_owned()),
        FieldType::Integer => SqlValue::Int(value.as_i64()?),
        FieldType::Float => SqlValue::Float(value.as_f64()?),
        FieldType::Boolean => SqlValue::Bool(value.as_bool()?),
        FieldType::DateTime => {
            let time = DateTime::parse_from_rfc3339(value.as_str()?).ok()?;
            timestamp(time.with_timezone(&Utc))
        }
        FieldType::Json => SqlValue::Json(value.clone()),
        FieldType::Bytes => SqlValue::Bytes(
            value
                .as_array()?
                .iter()
                .map(|byte| byte.as_u64().and_then(|byte| u8::try_from(byte).ok()))
                .collect::<Option<_>>()?,
        ),
    })
}
