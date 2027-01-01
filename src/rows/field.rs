use std::marker::PhantomData;

use super::{FieldValue, Filter};

/// A column of `E` that holds a `T`, such as `Note::TITLE`.
///
/// The derive macro creates one for each field. The methods build a [`Filter`].
pub struct Field<E, T> {
    name: &'static str,
    types: PhantomData<fn() -> (E, T)>,
}

/// An encrypted column. It can be set, but not compared: the same value is
/// encrypted differently in each row.
pub struct EncryptedField<E, T> {
    name: &'static str,
    types: PhantomData<fn() -> (E, T)>,
}

/// A column of `E`, encrypted or not.
pub trait FieldOf<E>: sealed::Sealed {
    /// The type of the value.
    type Value: FieldValue;

    #[doc(hidden)]
    const IS_ENCRYPTED: bool;

    /// The logical name.
    fn name(&self) -> &'static str;
}

mod sealed {
    pub trait Sealed {}

    impl<E, T> Sealed for super::Field<E, T> {}
    impl<E, T> Sealed for super::EncryptedField<E, T> {}
}

macro_rules! fields {
    ($($Field:ident: $is_encrypted:literal),+) => {
        $(
            impl<E, T> $Field<E, T> {
                /// Refers to a field by its logical name.
                ///
                /// The derive macro does this for the fields of the struct. Do
                /// it by hand for a column that the struct does not have, but
                /// that was added to its [description](super::Entity::describe).
                /// Queries panic if the entity has no such field.
                pub const fn new(name: &'static str) -> Self {
                    Self {
                        name,
                        types: PhantomData,
                    }
                }
            }

            impl<E, T> Clone for $Field<E, T> {
                fn clone(&self) -> Self {
                    *self
                }
            }

            impl<E, T> Copy for $Field<E, T> {}

            impl<E, T: FieldValue> FieldOf<E> for $Field<E, T> {
                type Value = T;

                const IS_ENCRYPTED: bool = $is_encrypted;

                fn name(&self) -> &'static str {
                    self.name
                }
            }
        )+
    };
}

fields!(Field: false, EncryptedField: true);

// -------------------- Filters --------------------

macro_rules! comparisons {
    ($($(#[$doc:meta])* $method:ident;)+) => {
        $(
            $(#[$doc])*
            pub fn $method(self, value: impl Into<T>) -> Filter<E> {
                Filter::compare(self.name, |column, value| column.$method(value), &value.into())
            }
        )+
    };
}

impl<E, T: FieldValue> Field<E, T> {
    comparisons! {
        /// The value is less than `value`.
        lt;
        /// The value is less than or equal to `value`.
        lte;
        /// The value is greater than `value`.
        gt;
        /// The value is greater than or equal to `value`.
        gte;
    }

    /// The value is `value`. `None` matches `NULL`.
    pub fn eq(self, value: impl Into<T>) -> Filter<E> {
        Filter::equal(self.name, &value.into())
    }

    /// The value is not `value`. Unlike in SQL, this includes `NULL`.
    pub fn ne(self, value: impl Into<T>) -> Filter<E> {
        Filter::not_equal(self.name, &value.into())
    }

    /// The value is one of `values`.
    pub fn is_in(self, values: impl IntoIterator<Item = impl Into<T>>) -> Filter<E> {
        Filter::one_of(
            self.name,
            values.into_iter().map(|value| value.into().to_sql()),
        )
    }
}
