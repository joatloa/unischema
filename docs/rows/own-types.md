---
title: Types of your own
label: Own types
description: Use your own types as fields.
icon: shapes
---

A type can be a field if it is stored as one of the [built-in types](../reference/field-types.md#rust-types). Say which one, and how to convert it:

```rust
use unischema::rows::Stored;

#[derive(Clone)]
struct Email(String);

impl Stored for Email {
    type As = String;
}

impl From<Email> for String {
    fn from(email: Email) -> Self {
        email.0
    }
}

impl TryFrom<String> for Email {
    type Error = &'static str;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        if text.contains('@') { Ok(Self(text)) } else { Err("not an email address") }
    }
}
```

Values are checked when they are read, too. If the database holds something that isn't an email address, you get an error and not a wrong `Email`.
