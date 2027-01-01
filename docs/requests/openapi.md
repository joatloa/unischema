---
title: OpenAPI
description: Describe the fields that plugins added in your API documentation.
icon: file-json
---

Give each `Input` a name, and use it in the macro of [Utoipa](https://docs.rs/utoipa):

```rust,ignore
type UpdateUserInput = Input<UpdateUserRequest, User, Update>;

#[utoipa::path(patch, path = "/user", request_body = UpdateUserInput, responses(...))]
async fn update_user(input: UpdateUserInput) { /* ... */ }
```

The description refers to a part that depends on your schema. `openapi_components(entity)` creates these parts. Add them to the document of your router:

| Part | For |
|---|---|
| `UserCreateFields` | `Input` with `Create` |
| `UserUpdateFields` | `Input` with `Update` |
| `UserFields` | Responses. In your types, write `AdditionalFieldsOf` |
