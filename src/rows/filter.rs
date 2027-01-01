use std::marker::PhantomData;

use uniquery::{Expr, col, lit, node::SqlValue};

use super::FieldValue;

/// Which rows of `E` a query is about.
///
/// The methods of a [`Field`](super::Field) create filters, and
/// [`and`](Self::and) and [`or`](Self::or) combine them:
///
/// ```ignore
/// Note::AUTHOR_ID.eq(author).and(Note::DONE.eq(false).or(Note::PINNED.eq(true)))
/// ```
pub struct Filter<E> {
    condition: Condition,
    entity: PhantomData<fn() -> E>,
}

/// Compares a column with a value.
type Compare = fn(Expr, SqlValue) -> Expr;

enum Condition {
    All,
    Compare(&'static str, Compare, SqlValue),
    Null(&'static str),
    NotNull(&'static str),
    In(&'static str, Vec<SqlValue>),
    And(Box<Self>, Box<Self>),
    Or(Box<Self>, Box<Self>),
}

impl<E> Filter<E> {
    fn new(condition: Condition) -> Self {
        Self {
            condition,
            entity: PhantomData,
        }
    }

    // ----- Construction

    /// Every row.
    pub fn all() -> Self {
        Self::new(Condition::All)
    }

    pub(super) fn compare(name: &'static str, compare: Compare, value: &impl FieldValue) -> Self {
        Self::new(Condition::Compare(name, compare, value.to_sql()))
    }

    pub(super) fn equal(name: &'static str, value: &impl FieldValue) -> Self {
        match value.to_sql() {
            SqlValue::Null => Self::new(Condition::Null(name)),
            value => Self::new(Condition::Compare(
                name,
                |column, value| column.eq(value),
                value,
            )),
        }
    }

    pub(super) fn not_equal(name: &'static str, value: &impl FieldValue) -> Self {
        match value.to_sql() {
            SqlValue::Null => Self::new(Condition::NotNull(name)),
            value => Self::new(Condition::Compare(
                name,
                |column, value| column.ne(value),
                value,
            ))
            .or(Self::new(Condition::Null(name))),
        }
    }

    pub(super) fn one_of(name: &'static str, values: impl Iterator<Item = SqlValue>) -> Self {
        Self::new(Condition::In(name, values.collect()))
    }

    // ----- Combination

    /// Both filters match.
    #[must_use]
    pub fn and(self, other: Self) -> Self {
        Self::new(Condition::And(
            Box::new(self.condition),
            Box::new(other.condition),
        ))
    }

    /// At least one of the filters matches.
    #[must_use]
    pub fn or(self, other: Self) -> Self {
        Self::new(Condition::Or(
            Box::new(self.condition),
            Box::new(other.condition),
        ))
    }

    // ----- SQL

    /// Writes the condition, with the names that `column` returns.
    pub(super) fn into_expr(self, column: &impl Fn(&str) -> String) -> Expr {
        self.condition.into_expr(column)
    }
}

impl Condition {
    fn into_expr(self, column: &impl Fn(&str) -> String) -> Expr {
        match self {
            Self::All => lit(1).eq(lit(1)),
            Self::Compare(name, compare, value) => compare(col(column(name)), value),
            Self::Null(name) => col(column(name)).is_null(),
            Self::NotNull(name) => col(column(name)).is_not_null(),
            Self::In(name, values) => col(column(name)).in_(values),
            Self::And(left, right) => left.into_expr(column).and(right.into_expr(column)),
            Self::Or(left, right) => left.into_expr(column).or(right.into_expr(column)),
        }
    }
}
