//! The generated tables, compared with those that Authr's scripts create.

use unischema::{
    Overrides,
    migrate::{Dialect, render_template},
};

use crate::{
    auth_schema::{ENTITIES, auth_schema, renamed},
    common::{
        TestPool, create,
        dump::{Column, dump},
        on_every_database, run,
    },
};

on_every_database!(the_tables_are_those_of_authr);

async fn the_tables_are_those_of_authr<P: TestPool>(new_pool: impl AsyncFn() -> P) {
    let script = match P::DIALECT {
        Dialect::Sqlite => include_str!("../auth_schema/sqlite.sql"),
        Dialect::Postgres => include_str!("../auth_schema/postgres.sql"),
        Dialect::MySql => include_str!("../auth_schema/mysql.sql"),
        _ => unreachable!(),
    };

    for overrides in [Overrides::new(), renamed()] {
        let schema = auth_schema(&overrides);

        // ----- Create Both
        let today = new_pool().await;
        let sql = render_template(script, P::DIALECT, &schema).unwrap();
        run(&today, &sql).await;
        let generated = new_pool().await;
        create(&generated, &schema).await;

        // ----- Compare
        let mut today = dump(&today).await;
        for table in today.values_mut() {
            for column in table.columns.values_mut() {
                decided(column, P::DIALECT);
            }
        }
        assert_eq!(today.len(), ENTITIES.len());
        assert_eq!(dump(&generated).await, today);
    }
}

/// Applies the differences that were decided. No others may remain.
fn decided(column: &mut Column, dialect: Dialect) {
    // The database has no defaults, because Rust sets every value.
    column.default = None;

    // Booleans are `BOOLEAN` everywhere, and SQLite only knows one integer.
    let data_type = match (dialect, column.data_type.as_str()) {
        (Dialect::Sqlite, "smallint") => "boolean",
        (Dialect::Sqlite, "bigint") => "integer",
        (Dialect::Postgres, "smallint()") => "boolean()",
        (Dialect::MySql, "smallint") => "tinyint(1)",
        (_, same) => same,
    };
    column.data_type = data_type.to_owned();
}
