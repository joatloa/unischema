//! The table of notes, and an endpoint that creates one.

use chrono::{DateTime, Utc};
use serde::Deserialize;
use serde_json::json;
use sqlx::SqlitePool;
use uniroute::{Endpoint, HttpResponse, Method, Router, StatusCode, extract::Data};
use unischema::{
    AdditionalFields, FieldError, Schema, SchemaError,
    http::{Create, Input, returned_fields},
    rows::{Entity, Table},
};
use uuid::Uuid;

#[derive(Entity)]
#[entity(table = "notes")]
pub struct Note {
    #[field(id)]
    pub id: Uuid,

    #[field(max_length = 100)]
    pub title: String,

    #[field(created_at, index)]
    pub created_at: DateTime<Utc>,

    /// What other modules added.
    #[field(additional)]
    pub additional_fields: AdditionalFields,
}

pub fn register(schema: &mut Schema) -> Result<(), SchemaError> {
    schema.register::<Note>()
}

// -------------------- Endpoint --------------------

#[derive(Deserialize)]
struct CreateNote {
    title: String,
}

async fn create_note(
    notes: Data<Table<Note>>,
    pool: Data<SqlitePool>,
    input: Input<CreateNote, Note, Create>,
) -> HttpResponse {
    let (body, additional_fields) = input.into_parts();
    let mut note = Note {
        id: Uuid::new_v4(),
        title: body.title,
        created_at: DateTime::default(),
        additional_fields,
    };
    if let Err(error) = notes.insert(&mut &*pool, &mut note).await {
        eprintln!("{error}");
        return HttpResponse::InternalServerError().finish();
    }

    // ----- Build Response
    let mut answer = returned_fields(notes.entity(), &note.additional_fields);
    answer.insert("title".to_owned(), note.title.into());
    HttpResponse::Ok().json(answer)
}

pub fn router(schema: Schema, pool: SqlitePool) -> Result<Router, Box<dyn std::error::Error>> {
    // Finds mistakes now instead of in the first request.
    Input::<CreateNote, Note, Create>::check(&schema)?;

    let router = Router::new()
        .app_data(Table::<Note>::new(&schema)?)
        .app_data(schema)
        .app_data(pool)
        .on_error(|error, _request| async move {
            match error.downcast_ref::<FieldError>() {
                Some(field) => HttpResponse::BadRequest()
                    .json(json!({"code": field.code(), "message": field.to_string()})),
                None => HttpResponse::build(StatusCode::INTERNAL_SERVER_ERROR).finish(),
            }
        })
        .endpoint(
            Endpoint::path("/notes")
                .method(Method::POST)
                .handler(create_note),
        )?;

    Ok(router)
}
