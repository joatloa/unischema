---
title: Move data
description: Run your own SQL once, as part of a migration.
icon: move
---

Sometimes a new column has to be filled from an old one. A **data step** is SQL that runs once, after the other changes of the next file:

```rust
use unischema::{Schema, SchemaError};

fn register(schema: &mut Schema) -> Result<(), SchemaError> {
    schema.data_step(
        "profile/copy-names",
        "UPDATE {user} SET {user.displayName} = {user.name}",
    )
}
```

- **Names in curly brackets** are logical names. They become the table and column names that the application chose.
- **The first argument** identifies the step. The snapshot remembers it, so the step runs only once.
- **New databases skip it,** because they have no old data.
- **Undoing the migration** doesn't undo the step.
