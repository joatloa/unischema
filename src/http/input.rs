//! The extractor for request bodies with additional fields.

use std::{
    fmt,
    future::{Future, ready},
    marker::PhantomData,
    ops::Deref,
    pin::Pin,
};

use serde::{
    Deserialize, Deserializer,
    de::{DeserializeOwned, Error, MapAccess, Visitor, value::MapDeserializer},
};
use serde_json::Value;
use uniroute::{
    HttpRequest, Payload, UnirouteError,
    extract::{Extract, Json},
};

use super::{
    fields::{AdditionalFields, InputKind, client_input},
    keys::known_keys,
};
use crate::{EntityDef, EntityName, Schema, SchemaError};

// -------------------- Input --------------------

/// Extracts a JSON body that contains additional fields next to typed ones.
///
/// - `T` is a struct with the keys that the handler knows. It is available
///   through [`Deref`]. A struct without fields is fine too.
/// - `E` [names](EntityName) the entity. Every key that `T` does not know has to
///   be one of its [additional fields](EntityDef::additional_fields).
/// - `K` is [`Create`](super::Create) or [`Update`](super::Update).
///
/// The [`Schema`] has to be in the router's
/// [application data](uniroute::Router::app_data). See the
/// [module](crate::http) for an example.
///
/// # Errors
///
/// | Cause | Error | Status |
/// | --- | --- | --- |
/// | The body is not JSON, or does not fit `T` | [`Extractor`](UnirouteError::Extractor) | `400` |
/// | An additional field is rejected | `Extractor` with a [`FieldError`](crate::FieldError) | `400` |
/// | The schema is missing, or [`check`](Self::check) fails | [`Internal`](UnirouteError::Internal) | `500` |
///
/// Use [`UnirouteError::downcast_ref`] in
/// [`Router::on_error`](uniroute::Router::on_error) to tell clients which field
/// was rejected, and why.
///
/// # Checking something else first
///
/// Extraction happens before the handler runs, so a client could learn about
/// fields before the handler rejects the request for another reason. Take a
/// `Result<Input<T, E, K>, UnirouteError>` to look at the error later.
pub struct Input<T, E, K> {
    /// The checked values of the additional fields, by logical name.
    ///
    /// For [`Create`](super::Create), these include the defaults of fields that
    /// were not sent.
    pub additional: AdditionalFields,

    body: T,
    types: PhantomData<fn() -> (E, K)>,
}

impl<T, E, K> Input<T, E, K> {
    /// Returns the typed part and the additional fields.
    pub fn into_parts(self) -> (T, AdditionalFields) {
        (self.body, self.additional)
    }
}

impl<T, E, K> Deref for Input<T, E, K> {
    type Target = T;

    fn deref(&self) -> &T {
        &self.body
    }
}

impl<T: fmt::Debug, E, K> fmt::Debug for Input<T, E, K> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Input")
            .field("body", &self.body)
            .field("additional", &self.additional)
            .finish()
    }
}

// -------------------- Check --------------------

impl<T, E, K> Input<T, E, K>
where
    T: DeserializeOwned,
    E: EntityName,
    K: InputKind,
{
    /// Checks that requests of this type can work with `schema`.
    ///
    /// Every extraction does this too, and answers with an internal error. Call
    /// it when the application starts, to find mistakes before a client does.
    ///
    /// # Errors
    ///
    /// Fails if
    ///
    /// - the entity is not registered,
    /// - `T` is not a struct with named fields, or uses `#[serde(flatten)]`,
    /// - an additional field has the name of a key of `T`, regardless of case,
    ///   so that clients could not set it, or
    /// - the request [creates](super::Create) a record, but nothing can supply a
    ///   required additional field: it neither accepts input nor has a default.
    pub fn check(schema: &Schema) -> Result<(), SchemaError> {
        Self::entity(schema).map(drop)
    }

    fn entity(schema: &Schema) -> Result<&EntityDef, SchemaError> {
        let entity = schema.require_entity(E::NAME)?;
        let keys =
            known_keys::<T>().ok_or(SchemaError::UnsupportedInput(std::any::type_name::<T>()))?;

        for field in entity.additional_fields() {
            let name = field.logical_name();
            if keys.iter().any(|key| key.eq_ignore_ascii_case(name)) {
                return Err(SchemaError::ReservedName {
                    entity: E::NAME.to_owned(),
                    field: name.to_owned(),
                    owner: field.owner().clone(),
                });
            }
            if K::IS_CREATE && field.is_required() && !field.is_input() && !field.has_default() {
                let reason = "is required, but nothing can supply it: give it a default, make it \
                              optional or let it accept input";
                return Err(entity.invalid_field(field, reason.to_owned()));
            }
        }

        Ok(entity)
    }
}

// -------------------- Extraction --------------------

impl<T, E, K> Extract for Input<T, E, K>
where
    T: DeserializeOwned + Send + 'static,
    E: EntityName,
    K: InputKind,
{
    type Error = UnirouteError;
    type Future = Pin<Box<dyn Future<Output = Result<Self, UnirouteError>> + Send>>;

    fn extract(request: &HttpRequest, payload: &mut Payload) -> Self::Future {
        // ----- Find the Entity
        let Some(schema) = request.app_data_arc::<Schema>() else {
            let reason = "`Input` needs the `Schema`: add it with `Router::app_data`";
            return Box::pin(ready(Err(UnirouteError::Internal(reason.into()))));
        };
        if let Err(error) = Self::check(&schema) {
            return Box::pin(ready(Err(UnirouteError::Internal(Box::new(error)))));
        }

        // ----- Read the Body
        let body = Json::<Body<T>>::extract(request, payload);
        Box::pin(async move {
            let Body { known, others } = body.await?.into_inner();

            let entity = schema
                .require_entity(E::NAME)
                .map_err(|error| UnirouteError::Internal(Box::new(error)))?;
            let additional = client_input::<K>(entity, others)
                .map_err(|error| UnirouteError::Extractor(Box::new(error)))?;

            Ok(Self {
                additional,
                body: known,
                types: PhantomData,
            })
        })
    }
}

// -------------------- Body --------------------

/// A JSON object, split into the keys that `T` knows and the others.
struct Body<T> {
    known: T,
    others: AdditionalFields,
}

impl<'de, T: DeserializeOwned> Deserialize<'de> for Body<T> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_map(BodyVisitor(PhantomData))
    }
}

struct BodyVisitor<T>(PhantomData<T>);

impl<'de, T: DeserializeOwned> Visitor<'de> for BodyVisitor<T> {
    type Value = Body<T>;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("a JSON object")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Body<T>, A::Error> {
        let keys = known_keys::<T>().unwrap_or_default();

        // A list keeps keys that were sent twice, which `T` then rejects.
        let mut known: Vec<(String, Value)> = Vec::new();
        let mut others = AdditionalFields::new();
        while let Some((key, value)) = map.next_entry::<String, Value>()? {
            if keys.contains(&key.as_str()) {
                known.push((key, value));
            } else {
                others.insert(key, value);
            }
        }

        let known = MapDeserializer::<_, serde_json::Error>::new(known.into_iter());
        Ok(Body {
            known: T::deserialize(known).map_err(A::Error::custom)?,
            others,
        })
    }
}
