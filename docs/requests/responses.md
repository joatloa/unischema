---
title: Responses
description: Send rows back without showing too much.
icon: reply
---

`returned_fields` prepares the additional fields for a response:

```rust
use serde_json::{Value, json};
use unischema::{AdditionalFields, EntityDef, http::returned_fields};

fn user_response(entity: &EntityDef, name: &str, additional: &AdditionalFields) -> Value {
    json!({
        "name": name,
        "more": returned_fields(entity, additional),
    })
}
```

- Fields with `with_returned(false)` are left out.
- Fields without a value become `null`, so that the keys are always the same.

In a response struct, use `#[serde(flatten)]` to put them next to your own fields.
