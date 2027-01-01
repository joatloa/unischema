---
title: Write migration files
label: Write files
description: Let a test write the SQL for your tables.
icon: file-plus
---

Only your program knows which plugins and names it uses. A separate command couldn't find out, so a **test** writes the files:

```rust,no_run
use unischema::{Schema, migrate::{Dialect, Migrations}};

fn schema() -> Schema {
    // The same schema that the application uses.
    Schema::new()
}

#[test]
fn migrations_are_up_to_date() {
    Migrations::sqlx("migrations", Dialect::Postgres)
        .name("app")
        .sync(&schema())
        .unwrap();
}
```

<Diagram title="From a change in your code to the database">

```mermaid
flowchart LR
  change["<b>Change</b><br/>your code"]:::yours --> test["Run the test,<br/>it writes SQL"]
  test --> review["<b>Review</b><br/>and commit"]:::yours --> apply["Apply it with<br/>sqlx or diesel"]
```

</Diagram>

<Steps>
  <Step title="Run the test">

  `cargo test` writes what is missing. It needs no database:

  ```text
  migrations/
    20270105120000_app.up.sql      makes the change
    20270105120000_app.down.sql    undoes it
    app.schema.json                the tables after the last file
  ```

  </Step>
  <Step title="Review and commit">

  Read the SQL, and commit all files, including the `.json`. The next change is compared with it.

  </Step>
  <Step title="Apply them">

  Use `sqlx migrate run`. For Diesel, write `Migrations::diesel` in the test, and use `diesel migration run`.

  </Step>
</Steps>

You can put migrations that you write yourself into the same folder.

## In CI

If the environment variable `CI` is set, as on GitHub Actions, the test writes nothing. It **fails** if a file is missing, so nobody can forget to commit one. Set this yourself with `read_only`.

Next, see [what becomes of a change](./changes.md).
