//! Finds out which keys a struct reads, from its `Deserialize` implementation.

use std::fmt;

use serde::{
    de::{DeserializeOwned, Error, Visitor},
    forward_to_deserialize_any,
};

/// Returns the keys that `T` reads, including aliases.
///
/// Returns `None` if `T` is not a struct with named fields, or if it flattens
/// another type, which hides the keys.
pub(super) fn known_keys<T: DeserializeOwned>() -> Option<&'static [&'static str]> {
    match T::deserialize(Probe) {
        Err(Outcome::Struct(keys)) => Some(keys),
        _ => None,
    }
}

/// A deserializer without data. A struct tells it its keys, and gets an error.
struct Probe;

/// What the type asked for.
#[derive(Debug)]
enum Outcome {
    Struct(&'static [&'static str]),
    Other,
}

impl fmt::Display for Outcome {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("this deserializer has no data")
    }
}

impl std::error::Error for Outcome {}

impl Error for Outcome {
    fn custom<T: fmt::Display>(_: T) -> Self {
        Self::Other
    }
}

impl<'de> serde::Deserializer<'de> for Probe {
    type Error = Outcome;

    fn deserialize_struct<V: Visitor<'de>>(
        self,
        _: &'static str,
        fields: &'static [&'static str],
        _: V,
    ) -> Result<V::Value, Outcome> {
        Err(Outcome::Struct(fields))
    }

    fn deserialize_any<V: Visitor<'de>>(self, _: V) -> Result<V::Value, Outcome> {
        Err(Outcome::Other)
    }

    forward_to_deserialize_any! {
        bool i8 i16 i32 i64 i128 u8 u16 u32 u64 u128 f32 f64 char str string bytes byte_buf
        option unit unit_struct newtype_struct seq tuple tuple_struct map enum identifier
        ignored_any
    }
}
