//! The document, compared with what Authr's types produce today.

use std::borrow::Cow;

use serde_json::{Map, Value, json};
use unischema::{EntityDef, FieldDef, FieldType, http::openapi_components};
use utoipa::{
    PartialSchema, ToSchema,
    openapi::{Ref, RefOr, Schema},
};

use crate::app::{App, example_fields, schema, string};

/// A type that stands for a generated component, as in Authr.
struct CreateFields;

impl PartialSchema for CreateFields {
    fn schema() -> RefOr<Schema> {
        RefOr::Ref(Ref::from_schema_name("UserCreateFields"))
    }
}

impl ToSchema for CreateFields {
    fn name() -> Cow<'static, str> {
        "UserCreateFields".into()
    }
}

// Authr's own request, which flattens the additional fields.
/// Registers a user.
#[derive(serde::Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[allow(dead_code)]
struct SignUpRequest {
    /// Email address of the user.
    email: String,
    password: String,
    name: String,
    image: Option<String>,
    #[serde(default)]
    remember_me: bool,
    #[serde(rename = "callbackURL")]
    callback_url: Option<String>,
    #[serde(flatten)]
    #[schema(value_type = CreateFields, inline)]
    additional_fields: Map<String, Value>,
}

#[tokio::test]
async fn requests_are_described_like_those_of_authr() {
    let document = App::new(schema(example_fields())).document().await;
    let schemas = &document["components"]["schemas"];

    // ----- The Whole Body
    let expected = serde_json::to_value(SignUpRequest::schema()).unwrap();
    assert_eq!(schemas["SignUpRequest"], expected);

    // ----- The Operation Refers to It
    let body = &document["paths"]["/sign-up/email"]["post"]["requestBody"];
    assert_eq!(
        body["content"]["application/json"]["schema"]["$ref"],
        "#/components/schemas/SignUpRequest"
    );
    for name in ["UserCreateFields", "UserUpdateFields", "UserFields"] {
        assert!(
            schemas
                .to_string()
                .contains(&format!("\"#/components/schemas/{name}\"")),
            "{name} is not used"
        );
    }
}

#[tokio::test]
async fn components_list_the_fields_that_apply() {
    let since = FieldDef::new("since", "since", FieldType::DateTime).with_default_value(
        // Only a fixed default can be documented.
        "2026-01-01T00:00:00Z",
    );
    let document = App::new(schema(example_fields().into_iter().chain([since])))
        .document()
        .await;
    let schemas = &document["components"]["schemas"];

    // ----- Create
    let create = &schemas["UserCreateFields"];
    assert_eq!(create["type"], "object");
    assert_eq!(create["required"], json!(["plan"]));
    assert_eq!(create["properties"]["plan"]["enum"], json!(["free", "pro"]));
    assert!(create["properties"]["note"].is_object());
    assert!(create["properties"].get("role").is_none());

    // ----- Update
    let update = &schemas["UserUpdateFields"];
    assert!(update.get("required").is_none());
    assert!(update["properties"].get("role").is_none());

    // ----- Response
    let user = &schemas["UserFields"];
    assert_eq!(user["properties"]["role"]["type"], "string");
    assert_eq!(user["properties"]["since"]["format"], "date-time");
    assert!(user["properties"].get("note").is_none());
    // Those of Authr itself belong to the typed part.
    assert!(user["properties"].get("email").is_none());
}

#[test]
fn every_type_has_a_schema() {
    let mut schema = unischema::Schema::new();
    schema
        .register_entity(EntityDef::new("two-factor", "two_factor"))
        .unwrap();
    let entity = schema.require_entity_mut("two-factor").unwrap();
    for (name, field_type) in [
        ("integer", FieldType::Integer),
        ("float", FieldType::Float),
        ("boolean", FieldType::Boolean),
        ("json", FieldType::Json),
        ("bytes", FieldType::Bytes),
    ] {
        let field = FieldDef::new(name, name, field_type).with_input(true);
        entity.add_field(field).unwrap();
    }
    entity
        .add_field(
            string("color")
                .with_required(false)
                .with_max_length(10)
                .with_allowed_values(["red"])
                .with_default_value("red"),
        )
        .unwrap();

    let (name, create) = openapi_components(entity).remove(0);
    assert_eq!(name, "TwoFactorCreateFields");
    assert_eq!(
        serde_json::to_value(create).unwrap()["properties"],
        json!({
            "integer": { "type": "integer", "format": "int64" },
            "float": { "type": "number", "format": "double" },
            "boolean": { "type": "boolean" },
            "json": { "type": ["object", "array", "string", "number", "boolean", "null"] },
            "bytes": {
                "type": "array",
                "items": { "type": "integer", "minimum": 0, "maximum": 255 }
            },
            "color": {
                "type": ["string", "null"], "enum": ["red", null], "default": "red",
                "maxLength": 10
            },
        })
    );
}
