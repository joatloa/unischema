---
title: Unischema
label: Introduction
template: landing
---

Unischema keeps one description of your database tables, and every part of a program can add to it. Everything else follows from that description.

<Diagram title="Everybody adds to one schema, and the rest follows from it">

```mermaid
flowchart LR
  app["<b>Your application</b>"]:::yours & plugins["<b>Plugins</b><br/>add fields and tables"]:::yours --> schema["<b>Schema</b><br/>one description"]
  schema --> files["Migration files"] & check["Check at startup"] & rows["Rows as structs"] & requests["Checked requests"]
```

</Diagram>

## Is it for you?

It helps if your tables are **not known when the program is compiled**:

| Situation | Example |
|---|---|
| Plugins add fields to the tables of others | A profile plugin adds `bio` to users |
| Applications choose the names | Your library says `user`, and they want `app_users` |
| Your library has tables, and its users have different databases | SQLite for one, PostgreSQL for another |

If you know all your tables, write migrations by hand with SQLx or Diesel. That is simpler.

## It is not an ORM

**Unischema owns the description of the tables. You own the queries.** There are no relations and no lazy loading. For anything beyond simple filters, you write the query with [Uniquery](https://joatloa.github.io/uniquery/).

## What you get

<Cards>
  <Card title="Tables as structs" icon="table" href="./tables/structs.md">One struct describes the table and holds its rows.</Card>
  <Card title="Open to plugins" icon="puzzle" href="./tables/modules.md">Modules add fields, and conflicts name both sides.</Card>
  <Card title="Migration files" icon="layers" href="./migrations/write-files.md">A test writes the SQL for SQLite, PostgreSQL or MySQL.</Card>
  <Card title="Check at startup" icon="shield-check" href="./migrations/check-at-startup.md">Find a missing column before your users do.</Card>
  <Card title="Typed rows" icon="rows-3" href="./rows/queries.md">Find, insert and update rows, with wrong types caught by the compiler.</Card>
  <Card title="Checked requests" icon="globe" href="./requests/read-a-body.md">Accept the fields that plugins added, without knowing them.</Card>
</Cards>

<Callout type="warning" title="In development">
Unischema isn't published yet, and any release before 1.0 can contain breaking changes. The [Authr](https://joatloa.github.io/authr/) library uses all of it.
</Callout>
