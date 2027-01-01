---
title: Encryption
description: Store single fields so that the database can't read them.
icon: key-round
---

Mark a field with `encrypted`, and give the table a `Cipher`:

```rust
use std::error::Error;

use unischema::{
    Schema, SchemaError,
    rows::{Cipher, CipherContext, Entity, Table},
};

#[derive(Entity)]
struct Token {
    #[field(id)]
    id: String,
    #[field(encrypted)]
    secret: String,
}

struct MyCipher;

impl Cipher for MyCipher {
    fn encrypt(
        &self,
        value: &str,
        context: &CipherContext<'_>,
    ) -> Result<String, Box<dyn Error + Send + Sync>> {
        // Call a cryptography library here, and include the context.
        todo!("encrypt {} bytes for {context:?}", value.len())
    }

    fn decrypt(
        &self,
        encrypted: &str,
        context: &CipherContext<'_>,
    ) -> Result<String, Box<dyn Error + Send + Sync>> {
        todo!("decrypt {} bytes for {context:?}", encrypted.len())
    }
}

fn tokens(schema: &Schema) -> Result<Table<Token>, SchemaError> {
    Table::with_cipher(schema, MyCipher)
}
```

Unischema doesn't encrypt by itself, because it can't manage your keys.

- **Use the context.** It names the entity, the field and the row. If your cipher authenticates it, nobody can copy an encrypted value into another row.
- **You can't forget the cipher.** `Table::new` doesn't compile for a table with such fields.
- **You can't search for encrypted fields,** so they have no filters.
