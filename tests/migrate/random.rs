//! Updating a database between any two schemas gives the same tables as
//! creating the second one directly.

use unidatabase::{Adapter, Backend};
use unischema::{EntityDef, FieldDef, FieldType, OnDelete, Schema, migrate::Dialect};

use crate::{
    cases::{field, string},
    common::{
        TestPool, create,
        dump::{assert_same, dump},
        migrate, on_every_database, run,
    },
};

on_every_database!(any_schema_can_follow_any_other);

async fn any_schema_can_follow_any_other<P: TestPool>(new_pool: impl AsyncFn() -> P) {
    // The servers take much longer to create a database. The drivers run the same
    // SQL, so each gets other schemas.
    let pairs = if P::DIALECT == Dialect::Sqlite {
        200
    } else {
        12
    };
    let first = if <P as Backend>::ADAPTER == Adapter::Diesel {
        1000
    } else {
        1
    };

    for seed in first..first + pairs {
        // ----- Update From the First to the Second
        let mut random = Random(seed);
        let [first, second] = [random.schema(), random.schema()];
        let pool = new_pool().await;
        let snapshot = create(&pool, &first).await;
        let original = dump(&pool).await;
        let (script, updated) = migrate(&snapshot, &second, true);
        run(&pool, &script.up).await;

        // ----- Create the Second Directly
        let direct = new_pool().await;
        create(&direct, &second).await;
        let context = format!("seed {seed}\n{}", script.up);
        assert_same(&dump(&pool).await, &dump(&direct).await, &context);

        // ----- Nothing Is Left to Do
        assert_eq!(migrate(&updated, &second, true).0.up, "", "{context}");

        // ----- Undo
        run(&pool, &script.down).await;
        let context = format!("seed {seed}\n{}", script.down);
        assert_same(&dump(&pool).await, &original, &context);
    }
}

// -------------------- Random Schemas --------------------

/// A small generator (xorshift), so that a seed always means the same schemas.
struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        // Small seeds need a few rounds before their bits are spread out.
        for _ in 0..4 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
        }
        self.0
    }

    /// True in `percent` of all cases.
    fn chance(&mut self, percent: u64) -> bool {
        self.next() % 100 < percent
    }

    /// Up to four entities. What cannot change later, such as the type of a
    /// field, only depends on its name.
    fn schema(&mut self) -> Schema {
        let mut schema = Schema::new();
        // Half of the schemas swap the names of the first two tables.
        let swap = self.chance(50);

        for number in 0..4_usize {
            if number > 1 && self.chance(30) {
                continue;
            }
            let table = match (number, swap) {
                (0, true) => "table_1".to_owned(),
                (1, true) => "table_0".to_owned(),
                (0 | 1, false) => format!("table_{number}"),
                _ if self.chance(50) => format!("table_{number}"),
                _ => format!("renamed_{number}"),
            };
            let entity = self.entity(number, &table, &schema);
            schema.register_entity(entity).unwrap();
        }

        schema
    }

    fn entity(&mut self, number: usize, table: &str, schema: &Schema) -> EntityDef {
        // ----- Fields
        let mut fields = vec![field("id", FieldType::Id)];
        for (position, field_type) in [
            FieldType::String,
            FieldType::Integer,
            FieldType::DateTime,
            FieldType::Json,
        ]
        .into_iter()
        .enumerate()
        {
            if self.chance(70) {
                let name = format!("f{position}");
                let mut field = field(&name, field_type).with_required(position % 2 == 0);
                if field_type == FieldType::String {
                    field = field.with_max_length(60);
                }
                if field_type != FieldType::Json {
                    field = field
                        .with_index(self.chance(40))
                        .with_unique(self.chance(30));
                }
                fields.push(field);
            }
        }
        for target in 0..=number {
            let entity = format!("e{target}");
            if self.chance(50) && (target == number || schema.entity(&entity).is_some()) {
                let on_delete = [OnDelete::Cascade, OnDelete::SetNull, OnDelete::Restrict];
                let reference = field(&format!("r{target}"), FieldType::Id)
                    .with_references(entity, on_delete[target % 3])
                    .with_required(false)
                    .with_index(self.chance(50));
                fields.push(reference);
            }
        }
        fields.push(string("always").with_max_length(20));

        // ----- Columns
        let fields = fields.into_iter().map(|field| {
            let name = field.logical_name().to_owned();
            if self.chance(30) {
                field.with_column_name(format!("renamed_{name}"))
            } else {
                field
            }
        });
        let mut entity = fields
            .collect::<Vec<FieldDef>>()
            .into_iter()
            .try_fold(
                EntityDef::new(format!("e{number}"), table),
                EntityDef::with_field,
            )
            .unwrap();

        // ----- Indexes Over Several Fields
        for fields in [["f0", "always"], ["r0", "f1"], ["always", "id"]] {
            if self.chance(50) && fields.iter().all(|field| entity.has_field(field)) {
                entity.add_index(fields, self.chance(50)).unwrap();
            }
        }

        entity
    }
}
