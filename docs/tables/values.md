---
title: Check values
description: Give fields defaults and rules.
icon: circle-check
---

A field knows which values it accepts. `check` returns the value to store, or an error:

```rust
use serde_json::json;
use unischema::{FieldDef, FieldType};

let name = FieldDef::new("name", "name", FieldType::String)
    .with_max_length(20)
    .with_validator(|value| match value.as_str().map(str::trim) {
        None | Some("") => Err("must not be empty".to_owned()),
        Some(name) => Ok(name.into()),
    });

assert_eq!(name.check(json!(" Ada ")), Ok(json!("Ada")));
assert_eq!(
    name.check(json!(" ")).unwrap_err().to_string(),
    "Field 'name' must not be empty"
);
```

A validator can do two things: reject a value, or return a better one. Here it removes the spaces around the name.

For a fixed list, use `with_allowed_values(["draft", "published"])`.

## Defaults

`with_default_value` is always the same, and `with_generated_default` calls a function each time. Both are applied in Rust when a row is inserted. **The database doesn't know about them**, so rows that you insert with SQL of your own don't get them.
