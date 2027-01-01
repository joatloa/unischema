---
title: Limits
description: What Unischema doesn't do, and what to do instead.
icon: octagon-alert
---

| Not supported | Instead |
|---|---|
| Relations, joins, sums | Write them with Uniquery, starting from [`Table::select`](../rows/queries.md#your-own-query) |
| Primary keys over several columns, `CHECK`, views, defaults in the database | Write a migration by hand, next to the generated ones |
| Changing the type of a column | [Do it by hand](../migrations/changes.md#changes-that-you-make-yourself) |

## Databases

- **MySQL 8.0.19 or newer** is needed. MariaDB isn't tested.
- **MySQL saves every statement at once.** If a migration fails halfway, continue it by hand.

## Undoing a migration

The tables and columns come back, but not their data. Columns accept `NULL` afterwards.
