//! Reads and documents fields that are only known at run time, in requests and
//! responses.
//!
//! A handler knows the keys of its own request body, but not the
//! [additional fields](crate::EntityDef::additional_fields) that the application
//! and plugins gave to an entity. The parts of this module take care of these:
//!
//! - [`Input`] reads a JSON body. It gives the known keys to a struct, and checks
//!   the others against the schema.
//! - [`client_input`] does the second half, for values that do not come from a
//!   JSON body.
//! - [`returned_fields`] leaves out of a response what clients may not see.
//! - [`openapi_components`] and [`AdditionalFieldsOf`] describe the fields in the
//!   OpenAPI document.
//!
//! # Example
//!
//! ```
//! use serde::Deserialize;
//! use unischema::{
//!     EntityDef, EntityName, FieldDef, FieldType, Schema,
//!     http::{Input, Update},
//! };
//! use uniroute::{
//!     Endpoint, Method, Router, StatusCode,
//!     test::{TestRequest, call_service},
//! };
//!
//! /// Names the entity for `Input`.
//! struct User;
//!
//! impl EntityName for User {
//!     const NAME: &'static str = "user";
//! }
//!
//! #[derive(Deserialize)]
//! struct UpdateUser {
//!     name: Option<String>,
//! }
//!
//! async fn update_user(input: Input<UpdateUser, User, Update>) -> String {
//!     format!("name: {:?}, bio: {}", input.name, input.additional["bio"])
//! }
//!
//! # #[tokio::main(flavor = "current_thread")]
//! # async fn main() -> Result<(), Box<dyn std::error::Error>> {
//! // The entity is registered first, and a plugin adds a field to it.
//! let mut schema = Schema::new();
//! schema.register_entity(EntityDef::new("user", "users"))?;
//! schema.require_entity_mut("user")?.add_field(
//!     FieldDef::new("bio", "bio", FieldType::String)
//!         .with_required(false)
//!         .with_input(true),
//! )?;
//!
//! let router = Router::new().app_data(schema).endpoint(
//!     Endpoint::path("/user").method(Method::PATCH).handler(update_user),
//! )?;
//!
//! let request = |body| TestRequest::patch().uri("/user").set_payload(body);
//! let response = call_service(&router, request(r#"{"name": "Ada", "bio": "Hi"}"#)).await?;
//! assert_eq!(response.status(), StatusCode::OK);
//!
//! // Nobody declared this field.
//! let response = call_service(&router, request(r#"{"role": "admin"}"#)).await?;
//! assert_eq!(response.status(), StatusCode::BAD_REQUEST);
//! # Ok(())
//! # }
//! ```

mod fields;
mod input;
mod keys;
mod openapi;

pub use fields::{AdditionalFields, Create, InputKind, Update, client_input, returned_fields};
pub use input::Input;
pub use openapi::{AdditionalFieldsOf, Response, Usage, openapi_components};
