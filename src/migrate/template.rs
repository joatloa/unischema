//! Fills table and column names from the schema into SQL.

use unidatabase::Dialect;

use super::{
    MigrateError,
    names::{quote, shorten},
};
use crate::Schema;

// -------------------- Rendering --------------------

/// Replaces the placeholders in `template`, which is SQL for
/// [`Schema::data_step`]:
///
/// | Placeholder | Result |
/// | --- | --- |
/// | `{user}` | The quoted table of the entity `user` |
/// | `{user.email}` | The quoted column of its field `email` |
/// | `{#idx_[user]_[user.email]}` | A quoted name built from those names, such as an index |
/// | `{{`, `}}` | A literal brace |
///
/// # Errors
///
/// Fails if a placeholder names an entity or field that is not registered.
pub fn render_template(
    template: &str,
    dialect: Dialect,
    schema: &Schema,
) -> Result<String, MigrateError> {
    let mut sql = String::with_capacity(template.len());
    let mut rest = template;

    while let Some(position) = rest.find(['{', '}']) {
        sql.push_str(&rest[..position]);
        let brace = &rest[position..=position];
        rest = &rest[position + 1..];

        // ----- Literal Brace
        if let Some(after) = rest.strip_prefix(brace) {
            sql.push_str(brace);
            rest = after;
            continue;
        }

        // ----- Placeholder
        let Some((placeholder, after)) = (brace == "{").then(|| rest.split_once('}')).flatten()
        else {
            return Err(MigrateError::Template(
                "it contains an unbalanced brace; write `{{` or `}}` for a literal one".to_owned(),
            ));
        };
        rest = after;

        if let Some(pattern) = placeholder.strip_prefix('#') {
            sql.push_str(&quote(&derive_name(pattern, schema)?, dialect));
        } else {
            sql.push_str(&quote(resolve(placeholder, schema)?, dialect));
        }
    }
    sql.push_str(rest);

    Ok(sql)
}

/// Looks up `entity` or `entity.field`.
fn resolve<'a>(name: &str, schema: &'a Schema) -> Result<&'a str, MigrateError> {
    let resolved = match name.split_once('.') {
        Some((entity, field)) => schema
            .entity(entity)
            .and_then(|entity| entity.column_name(field)),
        None => schema.entity(name).map(|entity| entity.table_name()),
    };

    resolved.ok_or_else(|| {
        MigrateError::Template(format!("it refers to '{name}', which is not in the schema"))
    })
}

/// Builds a name from a pattern in which `[entity]` and `[entity.field]` stand
/// for table and column names.
fn derive_name(pattern: &str, schema: &Schema) -> Result<String, MigrateError> {
    let mut name = String::new();
    let mut rest = pattern;

    while let Some((before, after)) = rest.split_once('[') {
        let (reference, after) = after.split_once(']').ok_or_else(|| {
            MigrateError::Template(format!("it contains an unbalanced bracket in '{pattern}'"))
        })?;
        name.push_str(before);
        name.push_str(resolve(reference, schema)?);
        rest = after;
    }
    name.push_str(rest);

    Ok(shorten(name))
}

// -------------------- Tests --------------------

#[cfg(test)]
mod tests {
    use crate::{EntityDef, FieldDef, FieldType};

    use super::*;

    fn schema(table: &str) -> Schema {
        let user = EntityDef::new("user", table)
            .with_field(FieldDef::new("email", "email_address", FieldType::String))
            .unwrap();
        let mut schema = Schema::new();
        schema.register_entity(user).unwrap();
        schema
    }

    #[test]
    fn fills_in_quoted_and_derived_names() {
        let template = "{user}.{user.email} {#idx_[user]_[user.email]} '{{}}'";

        assert_eq!(
            render_template(template, Dialect::Postgres, &schema("users")).unwrap(),
            r#""users"."email_address" "idx_users_email_address" '{}'"#
        );
        assert_eq!(
            render_template("{user}", Dialect::MySql, &schema("users")).unwrap(),
            "`users`"
        );
    }

    #[test]
    fn rejects_unknown_names_and_unbalanced_braces() {
        for template in ["{post}", "{user.name}", "{#idx_[post]}", "{user", "user}"] {
            assert!(
                render_template(template, Dialect::Sqlite, &schema("users")).is_err(),
                "{template}"
            );
        }
    }

    #[test]
    fn shortens_long_derived_names_and_keeps_them_distinct() {
        let render = |table: &str| {
            render_template(
                "{#idx_[user]_[user.email]}",
                Dialect::Postgres,
                &schema(table),
            )
            .unwrap()
        };
        let left = render(&"a".repeat(60));
        let right = render(&format!("{}b", "a".repeat(59)));

        assert_eq!(left.len(), 63 + 2);
        assert_ne!(left, right);
    }
}
