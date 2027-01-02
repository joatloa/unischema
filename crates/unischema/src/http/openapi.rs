//! Describes additional fields in the OpenAPI document.
//!
//! Derived schemas are fixed when the program is compiled, while the fields are
//! only known when it runs. So the derived schemas refer to components, which are
//! generated from the schema.

use std::{borrow::Cow, marker::PhantomData};

use serde_json::{Map, Value, json};
use utoipa::{
    PartialSchema, ToSchema,
    openapi::{AllOfBuilder, Ref, RefOr, Schema},
};

use super::{
    fields::{Create, Update, sealed::Sealed},
    input::Input,
};
use crate::{EntityDef, EntityName, FieldDef, FieldType};

// -------------------- Usage --------------------

/// Where additional fields appear: in requests that [`Create`] or [`Update`] a
/// record, or in a [`Response`].
pub trait Usage: Sealed + 'static {
    #[doc(hidden)]
    const PLACE: Place;
}

/// The fields are part of a response.
#[derive(Clone, Copy, Debug)]
pub enum Response {}

#[doc(hidden)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Place {
    Create,
    Update,
    Response,
}

impl Sealed for Response {}

impl Usage for Create {
    const PLACE: Place = Place::Create;
}

impl Usage for Update {
    const PLACE: Place = Place::Update;
}

impl Usage for Response {
    const PLACE: Place = Place::Response;
}

// -------------------- References --------------------

/// Stands for the additional fields of an entity in a derived OpenAPI schema.
///
/// [`Input`] refers to them on its own. Responses need this type:
///
/// ```
/// use serde::Serialize;
/// use unischema::{
///     AdditionalFields, EntityName,
///     http::{AdditionalFieldsOf, Response},
/// };
/// use utoipa::ToSchema;
///
/// struct User;
///
/// impl EntityName for User {
///     const NAME: &'static str = "user";
/// }
///
/// type ReturnedUserFields = AdditionalFieldsOf<User, Response>;
///
/// #[derive(Serialize, ToSchema)]
/// struct UserResponse {
///     name: String,
///
///     #[serde(flatten)]
///     #[schema(value_type = ReturnedUserFields, inline)]
///     additional_fields: AdditionalFields,
/// }
/// ```
///
/// The type alias is necessary, because Utoipa's macros expect a schema for each
/// generic argument that they see.
///
/// The document needs the component that this refers to: see
/// [`openapi_components`].
pub struct AdditionalFieldsOf<E, U>(PhantomData<fn() -> (E, U)>);

impl<E: EntityName, U: Usage> PartialSchema for AdditionalFieldsOf<E, U> {
    fn schema() -> RefOr<Schema> {
        RefOr::Ref(Ref::from_schema_name(component_name(E::NAME, U::PLACE)))
    }
}

impl<E: EntityName, U: Usage> ToSchema for AdditionalFieldsOf<E, U> {
    fn name() -> Cow<'static, str> {
        Cow::Owned(component_name(E::NAME, U::PLACE))
    }
}

/// Describes the whole body, under the name of `T`.
///
/// Give the type an alias, such as
/// `type SignUpInput = Input<SignUpRequest, User, Create>`, and use that in
/// `#[utoipa::path]`: its macro expects a schema for each generic argument that
/// it sees.
///
/// Do not use `T` elsewhere in the document, because its own schema has the same
/// name.
impl<T: ToSchema, E: EntityName, K: Usage> PartialSchema for Input<T, E, K> {
    fn schema() -> RefOr<Schema> {
        // The description of `T` is about the whole body.
        let mut known = T::schema();
        let description = match &mut known {
            RefOr::T(Schema::Object(object)) => object.description.take(),
            _ => None,
        };
        let body = AllOfBuilder::new()
            .item(AdditionalFieldsOf::<E, K>::schema())
            .item(known)
            .description(description);

        RefOr::T(Schema::AllOf(body.build()))
    }
}

impl<T: ToSchema, E: EntityName, K: Usage> ToSchema for Input<T, E, K> {
    fn name() -> Cow<'static, str> {
        T::name()
    }

    fn schemas(schemas: &mut Vec<(String, RefOr<Schema>)>) {
        T::schemas(schemas);
    }
}

// -------------------- Components --------------------

/// Builds the components that describe the additional fields of `entity`: for an
/// entity `user`, these are `UserCreateFields`, `UserUpdateFields` and
/// `UserFields`, the last one for responses.
///
/// Add those that the endpoints use to the document of the router. Otherwise, the
/// references to them lead nowhere.
///
/// ```
/// use unischema::{EntityDef, http::openapi_components};
/// use uniroute::Router;
/// use utoipa::openapi::{ComponentsBuilder, OpenApiBuilder};
///
/// let user = EntityDef::new("user", "users");
/// let components = openapi_components(&user)
///     .into_iter()
///     .fold(ComponentsBuilder::new(), |components, (name, schema)| {
///         components.schema(name, schema)
///     });
///
/// let document = OpenApiBuilder::new().components(Some(components.build())).build();
/// let router = Router::new().openapi_document(document);
/// ```
pub fn openapi_components(entity: &EntityDef) -> Vec<(String, Schema)> {
    [Place::Create, Place::Update, Place::Response]
        .into_iter()
        .map(|place| {
            let schema = serde_json::from_value(object(entity.additional_fields(), place))
                .expect("the description of an object is a valid schema");
            (component_name(entity.logical_name(), place), schema)
        })
        .collect()
}

fn component_name(entity: &str, place: Place) -> String {
    let suffix = match place {
        Place::Create => "CreateFields",
        Place::Update => "UpdateFields",
        Place::Response => "Fields",
    };
    // Names of components only allow some characters, unlike those of entities.
    let mut name = String::new();
    for word in entity.split(|character: char| !character.is_ascii_alphanumeric()) {
        let mut characters = word.chars();
        name.extend(characters.next().map(|first| first.to_ascii_uppercase()));
        name.push_str(characters.as_str());
    }

    name + suffix
}

fn object(fields: &[FieldDef], place: Place) -> Value {
    let mut properties = Map::new();
    let mut required = Vec::new();

    for field in fields {
        // ----- Visibility
        let is_visible = match place {
            Place::Create | Place::Update => field.is_input(),
            Place::Response => field.is_returned(),
        };
        if !is_visible {
            continue;
        }
        properties.insert(field.logical_name().to_owned(), property(field, place));

        // ----- Presence
        let is_required = match place {
            Place::Create => field.is_required() && !field.has_default(),
            Place::Update => false,
            Place::Response => true,
        };
        if is_required {
            required.push(field.logical_name());
        }
    }

    let mut object = json!({ "type": "object", "properties": properties });
    if !required.is_empty() {
        object["required"] = json!(required);
    }

    object
}

fn property(field: &FieldDef, place: Place) -> Value {
    let (name, mut schema) = match field.field_type() {
        FieldType::Id | FieldType::String => ("string", json!({})),
        FieldType::Integer => ("integer", json!({ "format": "int64" })),
        FieldType::Float => ("number", json!({ "format": "double" })),
        FieldType::Boolean => ("boolean", json!({})),
        FieldType::DateTime => ("string", json!({ "format": "date-time" })),
        FieldType::Bytes => (
            "array",
            json!({ "items": { "type": "integer", "minimum": 0, "maximum": 255 } }),
        ),
        // Any value. Utoipa cannot read a schema without a type.
        FieldType::Json => {
            return json!({
                "type": ["object", "array", "string", "number", "boolean", "null"]
            });
        }
    };

    // ----- Type
    schema["type"] = if field.is_required() {
        json!(name)
    } else {
        json!([name, "null"])
    };
    if let Some(length) = field.max_length() {
        schema["maxLength"] = json!(length);
    }

    // ----- Allowed Values and Default
    if let Some(values) = field.allowed_values() {
        let mut values: Vec<_> = values.iter().map(|value| json!(value)).collect();
        if !field.is_required() {
            values.push(Value::Null);
        }
        schema["enum"] = json!(values);
    }
    if place == Place::Create
        && let Some(default) = field.fixed_default()
    {
        schema["default"] = default.clone();
    }

    schema
}
