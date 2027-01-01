---
title: How it works
description: One description, and everything that is made from it.
icon: lightbulb
---

<Diagram title="Everybody adds to one schema, and the rest follows from it">

```mermaid
flowchart LR
  app["<b>Your application</b>"]:::yours & plugins["<b>Plugins</b><br/>add fields and tables"]:::yours --> schema["<b>Schema</b><br/>one description"]
  schema --> files["Migration files"] & check["Check at startup"] & rows["Rows as structs"] & requests["Checked requests"]
```

</Diagram>

When your program starts, every module adds its tables and fields to a **schema**. The schema is ordinary data in memory. It doesn't touch the database.

| Word | Meaning |
|---|---|
| **Schema** | All tables of the program |
| **Entity** | A table |
| **Field** | A column |
| **Additional field** | A field that somebody else added to an entity |
| **Snapshot** | A file that remembers how the tables looked after the last migration |

## Two names for everything

Entities and fields have a **logical name**, which code uses, and a name **in the database**:

| | Logical name | In the database |
|---|---|---|
| Entity | `user` | The table `users` |
| Field | `authorId` | The column `author_id` |
| Used in | Code, errors, the snapshot | SQL |
| Can it change? | No | Yes. It is then renamed, and the data stays |

So an application can call a table what it likes, and a plugin still finds it as `user`.

## From a change to the database

<Diagram title="From a change in your code to the database">

```mermaid
flowchart LR
  change["<b>Change</b><br/>your code"]:::yours --> test["Run the test,<br/>it writes SQL"]
  test --> review["<b>Review</b><br/>and commit"]:::yours --> apply["Apply it with<br/>sqlx or diesel"]
```

</Diagram>

Unischema never changes the database of a running application. It writes files that you can read first. [Write migration files](../migrations/write-files.md) explains each step.
