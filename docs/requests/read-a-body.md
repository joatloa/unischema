---
title: Read a request
description: Accept JSON with fields that you know, and fields that others added.
icon: inbox
---

Your handler knows the keys of its own request, but not those that plugins added. `Input` gives you both. It works with [Uniroute](https://joatloa.github.io/uniroute/), and needs the feature `http`.

```rust
use serde::Deserialize;
use unischema::{EntityName, Schema, http::{Input, Update}};
use uniroute::{Endpoint, Method, RouteError, Router};

struct User;

impl EntityName for User {
    const NAME: &'static str = "user";
}

#[derive(Deserialize)]
struct UpdateUserRequest {
    name: Option<String>,
}

async fn update_user(input: Input<UpdateUserRequest, User, Update>) -> String {
    let (body, additional) = input.into_parts();

    format!("name: {:?}, {} more", body.name, additional.len())
}

fn router(schema: Schema) -> Result<Router, RouteError> {
    Router::new().app_data(schema).endpoint(
        Endpoint::path("/user")
            .method(Method::PATCH)
            .handler(update_user),
    )
}
```

`into_parts` returns your struct, and the values of the additional fields. Those are checked already.

A struct with `#[derive(Entity)]` has its name already. Only without it, you implement `EntityName` as above.

## Which fields are additional?

Those that were added **after** the entity was registered:

```rust
use unischema::{EntityDef, FieldDef, FieldType, Schema, SchemaError};

fn schema() -> Result<Schema, SchemaError> {
    let mut schema = Schema::new();
    // The fields of the entity itself come first...
    schema.register_entity(
        EntityDef::new("user", "users")
            .with_field(FieldDef::new("id", "id", FieldType::Id))?
            .with_field(FieldDef::new("name", "name", FieldType::String))?,
    )?;

    // ...and additional ones later.
    schema.require_entity_mut("user")?.add_field(
        FieldDef::new("locale", "locale", FieldType::String)
            .with_required(false)
            .with_input(true),
    )?;

    Ok(schema)
}
```

Clients may only send a field that has `with_input(true)`.

## New or changed?

The third type says what kind of request it is:

| | `Create` | `Update` |
|---|---|---|
| Unknown field, or one without `with_input(true)` | Rejected | Rejected |
| Value of the wrong type, or that the validator rejects | Rejected | Rejected |
| Field that was not sent | Gets its default, or is rejected if it is required | Left out |

## Find mistakes at startup

Call `Input::<UpdateUserRequest, User, Update>::check(&schema)` when your application starts. It fails if an additional field has the same name as a key of your struct, or if the struct uses `#[serde(flatten)]`, which doesn't work here. Without the check, every request would fail with status 500.

For values that don't come from a JSON body, use `client_input`.
