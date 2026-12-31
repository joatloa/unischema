use super::SchemaError;

/// The longest identifier PostgreSQL keeps. MySQL allows one more character.
pub(crate) const MAX_NAME_BYTES: usize = 63;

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
