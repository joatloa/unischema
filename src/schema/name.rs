use super::SchemaError;

/// The longest identifier PostgreSQL keeps. MySQL allows one more character.
const MAX_NAME_BYTES: usize = 63;

/// Rejects names that cannot be used safely as an identifier.
///
/// Query builders read `a.b` as a table and a column and `a as b` as an alias,
/// so such a name would silently address something else.
pub(super) fn validate_name(kind: &'static str, name: &str) -> Result<(), SchemaError> {
    let invalid = |reason| {
        Err(SchemaError::InvalidName {
            kind,
            name: name.to_owned(),
            reason,
        })
    };

    if name.is_empty() {
        return invalid("it is empty");
    }
    if name.len() > MAX_NAME_BYTES {
        return invalid("it is longer than 63 bytes");
    }
    if name.contains('.') {
        return invalid("it contains '.'");
    }
    if name.contains(|c: char| c.is_whitespace() || c.is_control()) {
        return invalid("it contains whitespace or a control character");
    }
    if name.contains(['"', '\'', '`', '\\', '[', ']', '{', '}']) {
        return invalid("it contains a quote, a bracket or a backslash");
    }

    Ok(())
}

/// Compares names the way MySQL and SQLite do for columns.
pub(crate) fn same_name(left: &str, right: &str) -> bool {
    left.eq_ignore_ascii_case(right)
}

// -------------------- Derived Names --------------------

#[cfg(any(feature = "migrate", feature = "rows"))]
/// Shortens a derived name that is too long, keeping it unique with a hash.
/// PostgreSQL would cut it off instead, and MySQL would reject it.
pub(crate) fn shorten(name: String) -> String {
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

/// The name of the index over some columns, unless it is taken.
#[cfg(any(feature = "migrate", feature = "rows"))]
pub(crate) fn index_name(table: &str, columns: &[&str]) -> String {
    format!("idx_{table}_{}", columns.join("_"))
}
