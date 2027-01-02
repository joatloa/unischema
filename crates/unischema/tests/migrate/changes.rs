//! Every kind of change, on tables with rows.

use unidatabase::ExecuteSearch;
use unischema::{
    Schema,
    migrate::{Snapshot, check, compare, render_template},
};

use crate::{
    cases::{base, cases},
    common::{TestPool, on_every_database},
};

on_every_database!(changes_keep_rows_and_can_be_undone);

/// The number of authors called Ada, wherever the schema stores them.
async fn count_ada<P: TestPool>(mut pool: &P, schema: &Schema) -> i64 {
    let sql = "SELECT COUNT(*) FROM {author} WHERE {author.name} = 'Ada'";
    let sql = render_template(sql, P::DIALECT, schema).unwrap();
    let (count,) = pool.execute_search_one(sql).await.unwrap();

    count
}

async fn changes_keep_rows_and_can_be_undone<P: TestPool>(pool: P) {
    // ----- Tables With Rows
    let before = base();
    let created = compare(&Snapshot::empty(P::DIALECT).unwrap(), &before, false).unwrap();
    pool.run_script(&created.script().unwrap().up).await;
    let insert = "INSERT INTO {author} ({author.id}, {author.name}, {author.nick}) \
                  VALUES ('1', 'Ada', 'a'); \
                  INSERT INTO {note} ({note.id}, {note.author}, {note.title}) \
                  VALUES ('1', '1', 'Hello');";
    pool.run_script(&render_template(insert, P::DIALECT, &before).unwrap())
        .await;

    for case in cases() {
        let change = compare(&created.snapshot, &case.after, true).unwrap();
        let script = change.script().unwrap();

        // ----- Apply
        pool.run_script(&script.up).await;
        if let Err(error) = check(&pool, &case.after).await {
            panic!("{}: {error}", case.name);
        }
        assert_eq!(count_ada(&pool, &case.after).await, 1, "{}", case.name);

        // ----- Nothing Is Left to Do
        let again = compare(&change.snapshot, &case.after, true).unwrap();
        assert!(again.changes.is_empty(), "{}", case.name);

        // ----- Undo, So That the Next Case Can Start
        pool.run_script(&script.down).await;
        if let Err(error) = check(&pool, &before).await {
            panic!("{}: {error}", case.name);
        }
        assert_eq!(count_ada(&pool, &before).await, 1, "{}", case.name);
    }
}
