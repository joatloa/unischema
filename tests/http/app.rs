//! Authr's `/sign-up/email` and `/update-user`, reduced to what concerns the
//! fields of a user.

use std::sync::{Arc, Mutex};

use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Value, json};
use uniroute::{
    Endpoint, HttpResponse, OpenApiDocument, Router, StatusCode, UnirouteError,
    extract::Data,
    test::{TestRequest, call_service, read_body},
};
use unischema::{
    EntityName, FieldDef, FieldError, FieldType, Overrides, Schema,
    http::{
        AdditionalFields, AdditionalFieldsOf, Create, Input, Response, Update, openapi_components,
        returned_fields,
    },
};
use utoipa::{
    ToSchema,
    openapi::{ComponentsBuilder, InfoBuilder, OpenApiBuilder},
};

use crate::auth_schema::auth_schema;

// -------------------- Schema --------------------

pub struct User;

impl EntityName for User {
    const NAME: &'static str = "user";
}

/// Authr's schema with more fields for users.
pub fn schema(fields: impl IntoIterator<Item = FieldDef>) -> Schema {
    let mut schema = auth_schema(&Overrides::new());
    schema.set_registrant("the application");
    let user = schema.require_entity_mut("user").unwrap();
    for field in fields {
        user.add_field(field).unwrap();
    }
    schema
}

/// A field like those that applications add in Authr, which accept input.
pub fn string(name: &str) -> FieldDef {
    FieldDef::new(name, name, FieldType::String).with_input(true)
}

/// The same fields as in Authr's tests.
pub fn example_fields() -> Vec<FieldDef> {
    vec![
        string("role").with_default_value("user").with_input(false),
        string("locale")
            .with_column_name("preferred_locale")
            .with_required(false),
        string("plan").with_allowed_values(["free", "pro"]),
        string("nickname")
            .with_required(false)
            .with_validator(|value| match value.as_str().map(str::trim) {
                Some("") => Err("must not be empty".to_owned()),
                Some(text) => Ok(text.into()),
                None => Ok(value),
            }),
        string("note").with_required(false).with_returned(false),
    ]
}

// -------------------- Types --------------------

/// The only user, as the database would have it.
#[derive(Clone, Debug, Default)]
pub struct StoredUser {
    pub name: String,
    pub email: String,
    pub image: Option<String>,
    pub additional_fields: AdditionalFields,
}

pub type Store = Arc<Mutex<Option<StoredUser>>>;

type ReturnedUserFields = AdditionalFieldsOf<User, Response>;

#[derive(Serialize, ToSchema)]
struct UserResponse {
    name: String,
    email: String,
    image: Option<String>,

    #[serde(flatten)]
    #[schema(value_type = ReturnedUserFields, inline)]
    additional_fields: AdditionalFields,
}

impl UserResponse {
    fn new(schema: &Schema, user: StoredUser) -> Self {
        let entity = schema.entity(User::NAME).unwrap();

        Self {
            additional_fields: returned_fields(entity, &user.additional_fields),
            name: user.name,
            email: user.email,
            image: user.image,
        }
    }
}

#[derive(Serialize, ToSchema)]
struct UserBody {
    user: UserResponse,
}

// -------------------- Endpoints --------------------

/// Registers a user.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[allow(dead_code)]
pub struct SignUpRequest {
    /// Email address of the user.
    pub email: String,
    pub password: String,
    pub name: String,
    pub image: Option<String>,
    #[serde(default)]
    pub remember_me: bool,
    #[serde(rename = "callbackURL")]
    pub callback_url: Option<String>,
}

type SignUpInput = Input<SignUpRequest, User, Create>;

struct SignUp;

#[utoipa::path(
    post,
    path = "/sign-up/email",
    request_body = SignUpInput,
    responses((status = 200, description = "Registration completed.", body = UserBody)),
    impl_for = SignUp
)]
async fn sign_up_email(
    schema: Data<Schema>,
    store: Data<Store>,
    input: SignUpInput,
) -> HttpResponse {
    let (body, additional_fields) = input.into_parts();
    let user = StoredUser {
        name: body.name,
        email: body.email,
        image: body.image,
        additional_fields,
    };
    *store.lock().unwrap() = Some(user.clone());

    HttpResponse::Ok().json(UserBody {
        user: UserResponse::new(&schema, user),
    })
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateUserRequest {
    pub name: Option<String>,

    /// `null` removes it.
    #[serde(default, deserialize_with = "deserialize_optional_string")]
    pub image: Option<Option<String>>,
}

/// Preserves the distinction between an omitted field and an explicit `null`.
fn deserialize_optional_string<'de, D>(deserializer: D) -> Result<Option<Option<String>>, D::Error>
where
    D: Deserializer<'de>,
{
    Option::<String>::deserialize(deserializer).map(Some)
}

type UpdateUserInput = Input<UpdateUserRequest, User, Update>;

struct UpdateUser;

#[utoipa::path(
    patch,
    path = "/update-user",
    request_body = UpdateUserInput,
    responses((status = 200, description = "User successfully updated.", body = UserBody)),
    impl_for = UpdateUser
)]
async fn update_user(
    schema: Data<Schema>,
    store: Data<Store>,
    input: UpdateUserInput,
) -> HttpResponse {
    // ----- Validate
    if input.name.is_none() && input.image.is_none() && input.additional.is_empty() {
        return error(StatusCode::BAD_REQUEST, "NO_FIELDS_TO_UPDATE", None, "");
    }

    // ----- Update
    let (body, additional_fields) = input.into_parts();
    let mut store = store.lock().unwrap();
    let user = store.as_mut().unwrap();
    if let Some(name) = body.name {
        user.name = name;
    }
    if let Some(image) = body.image {
        user.image = image;
    }
    user.additional_fields.extend(additional_fields);

    HttpResponse::Ok().json(UserBody {
        user: UserResponse::new(&schema, user.clone()),
    })
}

// -------------------- Router --------------------

/// The format of Authr's errors.
fn error(status: StatusCode, code: &str, field: Option<&str>, message: &str) -> HttpResponse {
    HttpResponse::build(status).json(json!({
        "error": { "code": code, "field": field, "message": message }
    }))
}

/// Answers rejected fields with their code, as Authr does.
fn error_response(failure: &UnirouteError) -> HttpResponse {
    if let Some(field) = failure.downcast_ref::<FieldError>() {
        let message = field.to_string();
        return error(failure.status(), field.code(), Some(&field.field), &message);
    }

    let code = match failure.status() {
        StatusCode::BAD_REQUEST => "INVALID_REQUEST",
        _ => "INTERNAL_ERROR",
    };
    error(failure.status(), code, None, &failure.to_string())
}

fn document(schema: &Schema) -> OpenApiDocument {
    let components = openapi_components(schema.entity(User::NAME).unwrap())
        .into_iter()
        .fold(ComponentsBuilder::new(), |components, (name, schema)| {
            components.schema(name, schema)
        });

    OpenApiBuilder::new()
        .info(InfoBuilder::new().title("Test").version("1").build())
        .components(Some(components.build()))
        .build()
}

/// The application, without the schema.
pub fn router() -> Router {
    Router::new()
        .app_data(Store::default())
        .on_error(|error, _request| async move { error_response(&error) })
        .endpoint(Endpoint::handler_with_utoipa::<SignUp, _, _, _>(
            sign_up_email,
        ))
        .unwrap()
        .endpoint(Endpoint::handler_with_utoipa::<UpdateUser, _, _, _>(
            update_user,
        ))
        .unwrap()
}

pub struct App {
    router: Router,
}

/// A status and a JSON body.
pub struct Answer {
    pub status: StatusCode,
    pub body: Value,
}

impl Answer {
    /// The code and the field of an error.
    pub fn error(&self) -> (&str, Option<&str>) {
        let error = &self.body["error"];
        (
            error["code"].as_str().unwrap_or_default(),
            error["field"].as_str(),
        )
    }
}

impl App {
    pub fn new(schema: Schema) -> Self {
        let document = document(&schema);

        Self {
            router: router().app_data(schema).openapi_document(document),
        }
    }

    pub fn stored(&self) -> Option<StoredUser> {
        let store = self.router.get_app_data::<Store>().unwrap();
        store.lock().unwrap().clone()
    }

    pub fn clear(&self) {
        let store = self.router.get_app_data::<Store>().unwrap();
        *store.lock().unwrap() = None;
    }

    pub async fn sign_up(&self, body: impl ToString) -> Answer {
        let request = TestRequest::post().uri("/sign-up/email");
        send(&self.router, request.set_payload(body.to_string())).await
    }

    pub async fn update_user(&self, body: impl ToString) -> Answer {
        let request = TestRequest::patch().uri("/update-user");
        send(&self.router, request.set_payload(body.to_string())).await
    }

    pub async fn document(&self) -> Value {
        send(&self.router, TestRequest::get().uri("/api/openapi.json"))
            .await
            .body
    }
}

pub async fn send(router: &Router, request: TestRequest) -> Answer {
    let response = call_service(router, request).await.unwrap();
    let status = response.status();
    let body = read_body(response).await.unwrap();

    Answer {
        status,
        body: serde_json::from_slice(&body).unwrap_or(Value::Null),
    }
}

/// A valid sign-up, with more keys.
pub fn sign_up_with(extra: Value) -> Value {
    let mut body = json!({
        "email": "ada@example.com", "password": "correct horse", "name": "Ada",
    });
    let Value::Object(extra) = extra else {
        panic!("{extra} is not an object");
    };
    body.as_object_mut().unwrap().extend(extra);
    body
}
