---
title: What becomes of a change
description: Which changes are made for you, and which you make yourself.
icon: git-compare
---

The test compares your schema with the snapshot, such as `app.schema.json`. Things are recognised by their logical name:

| Change | Result |
|---|---|
| New entity, field or index | It is created |
| Same logical name, other table or column | It is renamed |
| New required field with a fixed default | Existing rows get the default |
| New required field without one, or a unique one | Existing rows have no value, and the file says so |
| Index is gone | It is dropped |
| Optional field becomes required | Nothing, since Rust checks it |
| Entity or field is gone | [Nothing at first](#remove-something) |
| Other type, length or reference, or a required field becomes optional | [Refused](#changes-that-you-make-yourself), unless the column already accepts `NULL` |

## Remove something

If a field or table is gone from your code, for example because you removed a plugin, it **stays in the database**. Nothing is lost by accident. `sync` lists such things in `unused`.

To delete them, call `allow_drops(true)`.

<Callout type="danger" title="This deletes data">
The next file then drops those tables and columns, with everything in them.
</Callout>

There is one case where you have to decide at once: a required column that nobody fills any more would make every new row fail. `sync` then stops until you allow drops.

## Changes that you make yourself

SQLite can't change the type of a column. So Unischema doesn't do it for any database, and `sync` tells you what to do:

1. Write a migration that changes the column.
2. Make the same change in the snapshot. The error tells you which key, such as `length`.

## Rename a field in your code

If you change a **logical** name, it looks as if one field were gone and another were new. Replace the name in the snapshot too, and nothing happens to the database.

## Two branches changed the tables

1. Take one version of the snapshot.
2. Delete the files that your branch generated.
3. Run the test again.
