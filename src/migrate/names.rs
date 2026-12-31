//! Names of indexes and constraints, which are derived from other names.

use unidatabase::Dialect;

use crate::schema::{MAX_NAME_BYTES, same_name};

/// Quotes an identifier. The schema does not accept names with quotes.
pub(super) fn quote(identifier: &str, dialect: Dialect) -> String {
    match dialect {
        Dialect::MySql => format!("`{identifier}`"),
        _ => format!("\"{identifier}\""),
    }
}

/// Shortens a derived name that is too long, keeping it unique with a hash.
/// PostgreSQL would cut it off instead, and MySQL would reject it.
pub(super) fn shorten(name: String) -> String {
    if name.len() <= MAX_NAME_BYTES {
        return name;
    }

    // FNV-1a: stable across releases, unlike the hasher of the standard library.
    let hash = name.bytes().fold(0x811c_9dc5_u32, |hash, byte| {
        (hash ^ u32::from(byte)).wrapping_mul(0x0100_0193)
    });
    let end = name.floor_char_boundary(MAX_NAME_BYTES - 9);

    format!("{}_{hash:08x}", &name[..end])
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
