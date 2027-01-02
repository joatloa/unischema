//! Names of indexes and constraints, which are derived from other names.

use unidatabase::Dialect;

use crate::schema::{same_name, shorten};

/// Quotes an identifier. The schema does not accept names with quotes.
pub(super) fn quote(identifier: &str, dialect: Dialect) -> String {
    match dialect {
        Dialect::MySql => format!("`{identifier}`"),
        _ => format!("\"{identifier}\""),
    }
}

/// Shortens `name`, and numbers it if it is one of `taken`.
pub(super) fn free(name: String, taken: &[&str]) -> String {
    let is_free = |name: &str| !taken.iter().any(|taken| same_name(taken, name));

    let first = shorten(name.clone());
    if is_free(&first) {
        return first;
    }
    (2_u32..)
        .map(|number| shorten(format!("{name}_{number}")))
        .find(|name| is_free(name))
        .expect("only finitely many names are taken")
}
