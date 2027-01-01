---
title: Contributing
description: Run the tests.
icon: git-pull-request
---

## Tests

The tests for SQLite need no server:

```sh
cargo test --all-features
```

For PostgreSQL and MySQL, start the containers and set the server URLs:

```sh
docker compose up -d --wait

export POSTGRES_URL=postgres://postgres:1234@127.0.0.1:15432/unischema_test
export MYSQL_URL=mysql://root:1234@127.0.0.1:13306/unischema_test

cargo test --all-features
```

Without these variables, server tests are skipped locally and fail in CI. Every test runs through SQLx and through Diesel.

The generated SQL is stored in `tests/migrate/sql`. If a change to it is intended, update it and review the difference:

```sh
UPDATE_SQL=1 cargo test --all-features --test migrate sql::
```

## Documentation

These pages are in the `docs` folder. `cargo test --doc --all-features` compiles their examples, and `npm ci` followed by `npm run dev` shows the website while you write.

[PLAN.md](https://github.com/joatloa/unischema/blob/main/PLAN.md) has the history of the project and its decisions.
