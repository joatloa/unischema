//! What the derive macro reads rows from, and writes them to.

use chrono::{DateTime, SecondsFormat, SubsecRound, Utc};
use serde_json::Value as Json;
use unidatabase::{DynamicRow, Value};
use uniquery::node::SqlValue;

use super::{Cipher, CipherContext, FieldValue, RowError};
use crate::{
    AdditionalFields, EntityDef, FieldDef, FieldError, FieldErrorKind, FieldType, SchemaError,
    values::to_sql,
};

// -------------------- Fields --------------------

/// Looks up a field that the struct has.
pub(super) fn find_field<'a>(
    entity: &'a EntityDef,
    name: &str,
) -> Result<&'a FieldDef, SchemaError> {
    entity
        .field(name)
        .ok_or_else(|| SchemaError::FieldNotFound {
            entity: entity.logical_name().to_owned(),
            field: name.to_owned(),
        })
}

/// The ID as the text that encrypted values belong to.
pub(super) fn id_text(id: &impl FieldValue) -> String {
    match id.to_sql() {
        SqlValue::Text(text) => text,
        // The derive macro only accepts text.
        other => format!("{other:?}"),
    }
}

/// Encrypts and decrypts the fields of one row.
pub(super) struct RowCipher<'a> {
    pub(super) cipher: Option<&'a dyn Cipher>,
    pub(super) entity: &'a EntityDef,
    pub(super) row_id: String,
}

/// A method of [`Cipher`].
type Convert = fn(
    &dyn Cipher,
    &str,
    &CipherContext<'_>,
) -> Result<String, Box<dyn std::error::Error + Send + Sync>>;

impl RowCipher<'_> {
    fn convert(&self, name: &str, text: &str, convert: Convert) -> Result<String, RowError> {
        let context = CipherContext {
            entity: self.entity.logical_name(),
            field: name,
            row_id: &self.row_id,
        };
        let converted = match self.cipher {
            Some(cipher) => convert(cipher, text, &context),
            // `Table::new` does not accept such an entity.
            None => Err("the table has no cipher".into()),
        };

        converted.map_err(|source| RowError::Cipher {
            field: name.to_owned(),
            source,
        })
    }

    /// Encrypts a value, unless it is `NULL`.
    pub(super) fn encrypt(&self, name: &str, value: SqlValue) -> Result<SqlValue, RowError> {
        match value {
            SqlValue::Text(text) => {
                let encrypted = self.convert(name, &text, |cipher, text, context| {
                    cipher.encrypt(text, context)
                })?;
                Ok(SqlValue::Text(encrypted))
            }
            other => Ok(other),
        }
    }
}

// -------------------- Reading --------------------

/// Reads the fields of a row by their logical names.
#[doc(hidden)]
pub struct RowReader<'a> {
    row: DynamicRow,
    cipher: RowCipher<'a>,
}

impl<'a> RowReader<'a> {
    pub(super) fn new<I: FieldValue>(
        row: DynamicRow,
        entity: &'a EntityDef,
        cipher: Option<&'a dyn Cipher>,
    ) -> Result<Self, RowError> {
        let mut reader = Self {
            row,
            cipher: RowCipher {
                cipher,
                entity,
                row_id: String::new(),
            },
        };
        // Only encrypted values need it.
        if cipher.is_some()
            && let Some(id) = entity.id_field()
            && let Some(value) = reader.row.get(id.column_name())
        {
            reader.cipher.row_id = id_text(&decode::<I>(id, value.clone())?);
        }
        Ok(reader)
    }

    /// Moves a value out of the row. Each column is read once, except for the ID.
    fn column(&mut self, field: &FieldDef) -> Result<Value, RowError> {
        let column = field.column_name();

        self.row.try_take(column).map_err(|_| RowError::Decode {
            column: column.to_owned(),
            reason: "the query did not select it".to_owned(),
        })
    }

    pub fn value<T: FieldValue>(&mut self, name: &str) -> Result<T, RowError> {
        let field = find_field(self.cipher.entity, name)?;

        decode(field, self.column(field)?)
    }

    pub fn encrypted<T: FieldValue>(&mut self, name: &str) -> Result<T, RowError> {
        let field = find_field(self.cipher.entity, name)?;
        let value = match decode::<Option<String>>(field, self.column(field)?)? {
            Some(encrypted) => {
                let text = self
                    .cipher
                    .convert(name, &encrypted, |cipher, text, context| {
                        cipher.decrypt(text, context)
                    })?;
                Value::Text(text)
            }
            None => Value::Null(None),
        };

        decode(field, value)
    }

    pub fn additional(&mut self) -> Result<AdditionalFields, RowError> {
        self.cipher
            .entity
            .additional_fields()
            .iter()
            .map(|field| {
                let value = from_sql(field, self.column(field)?)?;
                Ok((field.logical_name().to_owned(), value))
            })
            .collect()
    }
}

fn decode<T: FieldValue>(field: &FieldDef, value: Value) -> Result<T, RowError> {
    T::from_sql(value).map_err(|error| RowError::Decode {
        column: field.column_name().to_owned(),
        reason: error.to_string(),
    })
}

/// Converts a value of an additional field into JSON.
fn from_sql(field: &FieldDef, value: Value) -> Result<Json, RowError> {
    if value.is_null() {
        return Ok(Json::Null);
    }

    Ok(match field.field_type() {
        FieldType::Id | FieldType::String => decode::<String>(field, value)?.into(),
        FieldType::Integer => decode::<i64>(field, value)?.into(),
        FieldType::Float => decode::<f64>(field, value)?.into(),
        FieldType::Boolean => decode::<bool>(field, value)?.into(),
        FieldType::DateTime => decode::<DateTime<Utc>>(field, value)?
            .to_rfc3339_opts(SecondsFormat::AutoSi, true)
            .into(),
        FieldType::Json => decode(field, value)?,
        FieldType::Bytes => decode::<Vec<u8>>(field, value)?.into(),
    })
}

// -------------------- Writing --------------------

/// Column names with the values to write.
pub(super) type Values = Vec<(String, SqlValue)>;

/// What a row is written for.
pub(super) enum Purpose<'a> {
    /// The row is new.
    Insert,
    /// Every field is written.
    Save,
    /// Only what differs from this row is written.
    Change(&'a AdditionalFields),
    /// Nothing is written: the values are compared with later ones.
    Compare,
}

/// A value before it is encrypted.
#[derive(PartialEq)]
pub(super) struct PlainValue {
    pub(super) name: String,
    pub(super) value: SqlValue,
    pub(super) is_encrypted: bool,
}

/// Collects the values of a row by their logical names.
#[doc(hidden)]
pub struct RowWriter<'a> {
    pub(super) entity: &'a EntityDef,
    pub(super) purpose: Purpose<'a>,
    pub(super) now: DateTime<Utc>,
    pub(super) values: Vec<PlainValue>,
    /// Those of additional fields, with their columns.
    pub(super) additional_values: Values,
    /// The additional fields of the struct, if it has them.
    pub(super) additional_fields: Option<AdditionalFields>,
}

/// The time that is stored, so that a row equals what is read back.
pub(super) fn now() -> DateTime<Utc> {
    Utc::now().trunc_subsecs(6)
}

impl<'a> RowWriter<'a> {
    pub(super) fn new(entity: &'a EntityDef, purpose: Purpose<'a>) -> Self {
        Self {
            entity,
            purpose,
            now: now(),
            values: Vec::new(),
            additional_values: Values::new(),
            additional_fields: None,
        }
    }

    fn push(&mut self, name: &str, value: &impl FieldValue, is_encrypted: bool) {
        self.values.push(PlainValue {
            name: name.to_owned(),
            value: value.to_sql(),
            is_encrypted,
        });
    }

    pub fn value(&mut self, name: &str, value: &impl FieldValue) {
        self.push(name, value, false);
    }

    pub fn encrypted(&mut self, name: &str, value: &impl FieldValue) {
        self.push(name, value, true);
    }

    pub fn created_at(&mut self, name: &str, time: &mut DateTime<Utc>) {
        if matches!(self.purpose, Purpose::Insert) {
            *time = self.now;
        }
        self.value(name, time);
    }

    pub fn updated_at(&mut self, name: &str, time: &mut DateTime<Utc>) {
        if !matches!(self.purpose, Purpose::Compare) {
            *time = self.now;
        }
        self.value(name, time);
    }

    /// Checks the additional fields, and replaces them by the normalized values.
    pub fn additional(&mut self, fields: &mut AdditionalFields) -> Result<(), RowError> {
        match self.purpose {
            Purpose::Insert => {
                complete_additional(self.entity, fields)?;
                self.additional_values = additional_values(self.entity, fields)?;
            }
            Purpose::Save => self.additional_values = additional_values(self.entity, fields)?,
            Purpose::Change(before) => {
                let mut changed: AdditionalFields = fields
                    .iter()
                    .filter(|(name, value)| before.get(*name) != Some(value))
                    .map(|(name, value)| (name.clone(), value.clone()))
                    .collect();
                self.additional_values = additional_values(self.entity, &mut changed)?;
                fields.extend(changed);
            }
            Purpose::Compare => {}
        }

        self.additional_fields = Some(fields.clone());
        Ok(())
    }
}

/// Gives a new row the defaults of additional fields, and fails if a required
/// one is missing.
pub(super) fn complete_additional(
    entity: &EntityDef,
    fields: &mut AdditionalFields,
) -> Result<(), RowError> {
    for field in entity.additional_fields() {
        let name = field.logical_name();
        if fields.contains_key(name) {
            continue;
        }
        match field.default_value() {
            Some(value) => {
                fields.insert(name.to_owned(), value);
            }
            None if field.is_required() => {
                return Err(FieldError::new(name, FieldErrorKind::Missing).into());
            }
            None => {}
        }
    }

    Ok(())
}

/// Checks values of additional fields, and returns the columns to write.
///
/// `fields` is replaced by the normalized values.
pub(super) fn additional_values(
    entity: &EntityDef,
    fields: &mut AdditionalFields,
) -> Result<Values, RowError> {
    let mut values = Values::new();

    for (name, value) in fields {
        let field = entity
            .additional_fields()
            .iter()
            .find(|field| field.logical_name() == name)
            .ok_or_else(|| FieldError::new(name, FieldErrorKind::Unknown))?;

        *value = field.check(value.take())?;
        let sql = if value.is_null() {
            SqlValue::Null
        } else {
            to_sql(value, field.field_type()).ok_or_else(|| {
                let reason = "has a value of the wrong type".to_owned();
                FieldError::new(name, FieldErrorKind::Invalid(reason))
            })?
        };
        values.push((field.column_name().to_owned(), sql));
    }

    Ok(values)
}
