//! What `Input` does with bodies and mistakes that are not about a field.

use std::collections::HashMap;

use serde::Deserialize;
use serde_json::json;
use uniroute::{Endpoint, Method, Router, StatusCode, UnirouteError, test::TestRequest};
use unischema::{
    EntityName, Schema, SchemaError,
    http::{Create, Input, Update},
};

use crate::app::{App, SignUpRequest, User, router, schema, send, sign_up_with, string};

// -------------------- Bodies --------------------

#[tokio::test]
async fn malformed_bodies_are_errors_of_the_client() {
    let app = App::new(schema([]));

    for body in [
        "",
        "{",
        "[]",
        "null",
        // Missing, of the wrong type, and sent twice.
        r#"{"email": "a", "password": "b"}"#,
        r#"{"email": "a", "password": "b", "name": 1}"#,
        r#"{"email": "a", "password": "b", "name": "c", "name": "d"}"#,
    ] {
        let answer = app.sign_up(body).await;
        assert_eq!(answer.status, StatusCode::BAD_REQUEST, "{body}");
        assert_eq!(answer.error(), ("INVALID_REQUEST", None), "{body}");
    }
}

/// The keys come from `Deserialize`, so they are the ones that clients use.
#[tokio::test]
async fn known_keys_follow_the_attributes_of_serde() {
    #[derive(Debug, Deserialize)]
    #[serde(rename_all = "camelCase", deny_unknown_fields)]
    struct Body {
        first_name: String,
        #[serde(alias = "surname")]
        last_name: Option<String>,
        #[serde(skip)]
        hidden: u8,
    }

    async fn handler(input: Input<Body, User, Update>) -> String {
        let (body, additional) = input.into_parts();
        assert_eq!(body.hidden, 0);
        json!([body.first_name, body.last_name, additional]).to_string()
    }

    let router = Router::new()
        .app_data(schema([string("hidden"), string("bio")]))
        .endpoint(Endpoint::path("/").method(Method::POST).handler(handler))
        .unwrap();
    let body = json!({"firstName": "Ada", "surname": "L", "bio": "Hi", "hidden": "x"});
    let answer = send(&router, TestRequest::post().uri("/").set_json(body)).await;

    assert_eq!(
        answer.body,
        json!(["Ada", "L", {"bio": "Hi", "hidden": "x"}])
    );
}

#[tokio::test]
async fn handlers_can_look_at_the_error_themselves() {
    async fn handler(input: Result<Input<SignUpRequest, User, Create>, UnirouteError>) -> String {
        match input {
            Ok(input) => json!(input.name).to_string(),
            Err(error) => json!(error.status().as_u16()).to_string(),
        }
    }

    let router = Router::new()
        .app_data(schema([]))
        .endpoint(Endpoint::path("/").method(Method::POST).handler(handler))
        .unwrap();
    for (extra, expected) in [(json!({}), json!("Ada")), (json!({"other": 1}), json!(400))] {
        let request = TestRequest::post().uri("/").set_json(sign_up_with(extra));
        assert_eq!(send(&router, request).await.body, expected);
    }
}

// -------------------- Mistakes --------------------

#[tokio::test]
async fn a_missing_schema_is_an_internal_error() {
    async fn handler(_: Input<SignUpRequest, User, Create>) -> &'static str {
        "unreachable"
    }

    let endpoint = Endpoint::path("/").method(Method::POST).handler(handler);
    let router = router().endpoint(endpoint).unwrap();
    let request = TestRequest::post()
        .uri("/")
        .set_json(sign_up_with(json!({})));
    let answer = send(&router, request).await;

    assert_eq!(answer.status, StatusCode::INTERNAL_SERVER_ERROR);
    assert!(answer.body.to_string().contains("Router::app_data"));
}

/// Otherwise the key would go to the struct, and the field could never be set.
#[tokio::test]
async fn fields_cannot_hide_behind_known_keys() {
    // `password` is reserved by the schema already, `NAME` differs in case.
    for name in ["NAME", "Image"] {
        let mut schema = schema([]);
        let user = schema.require_entity_mut("user").unwrap();
        let field = string(name).with_column_name("other").with_required(false);
        user.add_field(field).unwrap();

        // ----- At Startup
        let error = Input::<SignUpRequest, User, Create>::check(&schema).unwrap_err();
        assert!(
            matches!(&error, SchemaError::ReservedName { field, .. } if field == name),
            "{error}"
        );

        // ----- In a Request
        let answer = App::new(schema).sign_up(sign_up_with(json!({}))).await;
        assert_eq!(answer.status, StatusCode::INTERNAL_SERVER_ERROR);
    }
}

#[test]
fn mistakes_are_found_at_startup() {
    #[derive(Deserialize)]
    #[allow(dead_code)]
    struct Flattened {
        #[serde(flatten)]
        others: HashMap<String, String>,
    }
    #[derive(Deserialize)]
    struct Empty {}
    struct Nobody;
    impl EntityName for Nobody {
        const NAME: &'static str = "nobody";
    }

    // ----- Entity
    let schema = schema([]);
    assert_eq!(
        Input::<Empty, Nobody, Update>::check(&schema),
        Err(SchemaError::EntityNotFound("nobody".into()))
    );

    // ----- Type of the Body
    type Check = fn(&Schema) -> Result<(), SchemaError>;
    for check in [
        Input::<Flattened, User, Update>::check as Check,
        Input::<HashMap<String, String>, User, Update>::check,
        Input::<String, User, Update>::check,
        Input::<(), User, Update>::check,
    ] {
        assert!(matches!(
            check(&schema),
            Err(SchemaError::UnsupportedInput(_))
        ));
    }
    assert_eq!(Input::<Empty, User, Update>::check(&schema), Ok(()));

    // ----- Only Creating Needs a Value
    let mut schema = schema;
    let user = schema.require_entity_mut("user").unwrap();
    user.add_field(string("extra").with_input(false)).unwrap();
    assert!(Input::<Empty, User, Create>::check(&schema).is_err());
    assert_eq!(Input::<Empty, User, Update>::check(&schema), Ok(()));
}
