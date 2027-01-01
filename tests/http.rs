//! Additional fields in requests, responses and the OpenAPI document.

use std::collections::HashMap;

use serde::Deserialize;
use serde_json::{Map, Value, json};
use uniroute::{
    Endpoint, HttpResponse, Method, Router, StatusCode, UnirouteError,
    test::{TestRequest, call_service, read_body_json},
};
use unischema::{
    EntityDef, EntityName, FieldDef, FieldError, FieldType, Schema,
    http::{
        AdditionalFieldsOf, Create, Input, Response, Update, client_input, openapi_components,
        returned_fields,
    },
};
use utoipa::{PartialSchema, ToSchema};

struct Note;

impl EntityName for Note {
    const NAME: &'static str = "note";
}

/// What the handlers know.
#[derive(Debug, Deserialize, ToSchema)]
#[allow(dead_code)]
struct Body {
    title: String,
}

fn string(name: &str) -> FieldDef {
    FieldDef::new(name, name, FieldType::String).with_input(true)
}

/// Notes with these additional fields.
fn schema(fields: impl IntoIterator<Item = FieldDef>) -> Schema {
    let own = FieldDef::new("own", "own", FieldType::String);
    let mut schema = Schema::new();
    schema
        .register_entity(EntityDef::new("note", "notes").with_field(own).unwrap())
        .unwrap();
    for field in fields {
        let note = schema.require_entity_mut("note").unwrap();
        note.add_field(field).unwrap();
    }
    schema
}

/// Answers with what it received.
async fn create(input: Input<Body, Note, Create>) -> HttpResponse {
    let (body, additional) = input.into_parts();
    HttpResponse::Ok().json(json!([body.title, additional]))
}

async fn update(input: Input<Body, Note, Update>) -> HttpResponse {
    let (body, additional) = input.into_parts();
    HttpResponse::Ok().json(json!([body.title, additional]))
}

fn router() -> Router {
    Router::new()
        .on_error(|error, _| async move {
            let answer = match error.downcast_ref::<FieldError>() {
                Some(field) => json!([field.code(), field.field]),
                None => json!(error.to_string()),
            };
            HttpResponse::build(error.status()).json(answer)
        })
        .endpoint(Endpoint::path("/").method(Method::POST).handler(create))
        .unwrap()
        .endpoint(Endpoint::path("/").method(Method::PATCH).handler(update))
        .unwrap()
}

async fn send(router: &Router, method: Method, body: impl ToString) -> (StatusCode, Value) {
    let request = TestRequest::get()
        .method(method)
        .uri("/")
        .set_payload(body.to_string());
    let response = call_service(router, request).await.unwrap();

    (response.status(), read_body_json(response).await.unwrap())
}

// -------------------- Input --------------------

#[tokio::test]
async fn additional_fields_are_checked() {
    let router = router().app_data(schema([
        string("color").with_allowed_values(["red"]),
        string("size").with_default_value("m"),
        string("place").with_required(false),
        string("secret").with_required(false).with_input(false),
    ]));
    let error = |code: &str, field: &str| Err(json!([code, field]));

    for (method, additional, expected) in [
        // ----- Create
        (
            Method::POST,
            json!({"color": "red"}),
            Ok(json!({"color": "red", "size": "m"})),
        ),
        (Method::POST, json!({}), error("FIELD_REQUIRED", "color")),
        // ----- Update
        (Method::PATCH, json!({}), Ok(json!({}))),
        (
            Method::PATCH,
            json!({"place": null}),
            Ok(json!({"place": null})),
        ),
        // ----- Rejected
        (
            Method::PATCH,
            json!({"color": "blue"}),
            error("FIELD_INVALID", "color"),
        ),
        (
            Method::PATCH,
            json!({"color": null}),
            error("FIELD_INVALID", "color"),
        ),
        (
            Method::PATCH,
            json!({"secret": "x"}),
            error("FIELD_READ_ONLY", "secret"),
        ),
        (
            Method::PATCH,
            json!({"other": 1}),
            error("FIELD_UNKNOWN", "other"),
        ),
        // The handler has to know the fields of the entity itself.
        (
            Method::PATCH,
            json!({"own": "x"}),
            error("FIELD_UNKNOWN", "own"),
        ),
    ] {
        let mut body = additional.clone();
        body["title"] = json!("Hello");
        let (status, answer) = send(&router, method, body).await;
        match expected {
            Ok(fields) => assert_eq!(answer, json!(["Hello", fields])),
            Err(error) => assert_eq!((status, answer), (StatusCode::BAD_REQUEST, error)),
        }
    }
}

#[tokio::test]
async fn malformed_bodies_are_rejected() {
    let router = router().app_data(schema([]));

    for body in [
        "",
        "[]",
        "{}",
        r#"{"title": 1}"#,
        r#"{"title": "a", "title": "b"}"#,
    ] {
        let (status, _) = send(&router, Method::POST, body).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    }
}

#[tokio::test]
async fn a_missing_schema_is_an_internal_error() {
    let (status, answer) = send(&router(), Method::POST, json!({"title": "a"})).await;

    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    assert!(answer.to_string().contains("Router::app_data"));
}

#[tokio::test]
async fn known_keys_follow_the_attributes_of_serde() {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Renamed {
        #[serde(alias = "name")]
        long_title: String,
    }
    async fn handler(input: Input<Renamed, Note, Update>) -> HttpResponse {
        HttpResponse::Ok().json(json!([input.long_title, input.additional]))
    }

    let router = Router::new()
        .app_data(schema([string("long_title")]))
        .endpoint(Endpoint::path("/").method(Method::POST).handler(handler))
        .unwrap();
    for key in ["longTitle", "name"] {
        let body = json!({key: "a", "long_title": "b"});
        let (_, answer) = send(&router, Method::POST, body).await;
        assert_eq!(answer, json!(["a", {"long_title": "b"}]));
    }
}

#[tokio::test]
async fn handlers_can_look_at_the_error() {
    async fn handler(input: Result<Input<Body, Note, Create>, UnirouteError>) -> HttpResponse {
        HttpResponse::Ok().json(input.is_err())
    }

    let router = Router::new()
        .app_data(schema([]))
        .endpoint(Endpoint::path("/").method(Method::POST).handler(handler))
        .unwrap();
    let (_, answer) = send(&router, Method::POST, json!({"title": "a", "other": 1})).await;
    assert_eq!(answer, json!(true));
}

#[test]
fn mistakes_are_found_at_startup() {
    #[derive(Deserialize)]
    #[allow(dead_code)]
    struct Flattened {
        #[serde(flatten)]
        others: HashMap<String, String>,
    }
    struct Nobody;
    impl EntityName for Nobody {
        const NAME: &'static str = "nobody";
    }

    // ----- Types
    let plain = schema([]);
    assert!(Input::<Body, Note, Create>::check(&plain).is_ok());
    assert!(Input::<Body, Nobody, Create>::check(&plain).is_err());
    assert!(Input::<Flattened, Note, Create>::check(&plain).is_err());
    assert!(Input::<String, Note, Create>::check(&plain).is_err());

    // ----- A Field That Nobody Could Set
    let hidden = schema([FieldDef::new("Title", "x", FieldType::String)]);
    let error = Input::<Body, Note, Update>::check(&hidden).unwrap_err();
    assert!(error.to_string().contains("reserved"), "{error}");

    // ----- A Value That Nobody Can Supply, Which Only Matters for New Rows
    let required = schema([string("a").with_input(false)]);
    let error = Input::<Body, Note, Create>::check(&required).unwrap_err();
    assert!(
        error.to_string().contains("nothing can supply it"),
        "{error}"
    );
    assert!(Input::<Body, Note, Update>::check(&required).is_ok());
}

// -------------------- Without a Request --------------------

#[test]
fn values_from_elsewhere_follow_the_same_rules() {
    let schema = schema([string("a").with_default_value("x").with_input(false)]);
    let note = schema.entity("note").unwrap();

    assert_eq!(client_input::<Create>(note, Map::new()).unwrap()["a"], "x");
    let sent = Map::from_iter([("a".to_owned(), json!("y"))]);
    let error = client_input::<Create>(note, sent).unwrap_err();
    assert_eq!(error.code(), "FIELD_READ_ONLY");
}

#[test]
fn responses_leave_out_hidden_fields() {
    let schema = schema([
        string("a"),
        string("empty").with_required(false),
        string("hidden").with_returned(false),
    ]);
    let stored = json!({"a": "1", "hidden": "2"});

    let returned = returned_fields(schema.entity("note").unwrap(), stored.as_object().unwrap());
    assert_eq!(Value::Object(returned), json!({"a": "1", "empty": null}));
}

// -------------------- OpenAPI --------------------

#[test]
fn bodies_refer_to_the_generated_components() {
    type CreateNote = Input<Body, Note, Create>;
    type NoteFields = AdditionalFieldsOf<Note, Response>;

    assert_eq!(CreateNote::name(), "Body");
    let body = serde_json::to_value(CreateNote::schema()).unwrap();
    assert_eq!(
        body["allOf"][0]["$ref"],
        "#/components/schemas/NoteCreateFields"
    );
    assert_eq!(body["allOf"][1]["required"], json!(["title"]));
    // What the struct says is about the whole body.
    assert_eq!(body["description"], "What the handlers know.");

    let fields = serde_json::to_value(NoteFields::schema()).unwrap();
    assert_eq!(fields["$ref"], "#/components/schemas/NoteFields");
}

#[test]
fn components_describe_the_fields_that_apply() {
    let schema = schema([
        string("color")
            .with_max_length(10)
            .with_allowed_values(["red"]),
        string("size").with_default_value("m").with_required(false),
        FieldDef::new("since", "since", FieldType::DateTime),
        string("hidden").with_required(false).with_returned(false),
    ]);
    let components = openapi_components(schema.entity("note").unwrap());
    let [create, update, response] = &components[..] else {
        panic!("there are {} components", components.len());
    };
    let json = |schema| serde_json::to_value(schema).unwrap();

    // ----- Create
    assert_eq!(create.0, "NoteCreateFields");
    assert_eq!(
        json(&create.1),
        json!({
            "type": "object",
            "required": ["color"],
            "properties": {
                "color": { "type": "string", "maxLength": 10, "enum": ["red"] },
                "size": { "type": ["string", "null"], "default": "m" },
                "hidden": { "type": ["string", "null"] },
            },
        })
    );

    // ----- Update
    assert_eq!(update.0, "NoteUpdateFields");
    assert_eq!(json(&update.1).get("required"), None);

    // ----- Response
    assert_eq!(response.0, "NoteFields");
    let response = json(&response.1);
    assert_eq!(response["required"], json!(["color", "size", "since"]));
    assert_eq!(response["properties"]["since"]["format"], "date-time");
}
