---
title: Report errors
label: Errors
description: Tell clients which field was wrong.
icon: circle-alert
---

A rejected field is a `FieldError`. Turn it into your format in the router's `on_error`:

```rust
use serde_json::json;
use unischema::FieldError;
use uniroute::{HttpResponse, Router};

let router = Router::new().on_error(|error, _request| async move {
    match error.downcast_ref::<FieldError>() {
        Some(field) => HttpResponse::build(error.status()).json(json!({
            "code": field.code(),
            "field": field.field,
            "message": field.to_string(),
        })),
        None => HttpResponse::build(error.status()).finish(),
    }
});
```

| Code | Meaning |
|---|---|
| `FIELD_UNKNOWN` | Nobody declared the field |
| `FIELD_READ_ONLY` | Clients may not set it |
| `FIELD_REQUIRED` | It is required, but was not sent |
| `FIELD_INVALID` | The value is not accepted |

Codes don't change, so clients can rely on them. The message is for people.

## Reject a request for another reason first

`Input` is read before your handler runs. If somebody who isn't signed in sends a wrong field, they would hear about the field first. To avoid that, take a `Result<Input<..>, UnirouteError>`, and look at it after your own checks.
