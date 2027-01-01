use unidatabase::{DatabaseError, TransactionCallback, Transactionable};

use super::RowError;

/// Runs `callback` in a transaction, which every error rolls back.
///
/// Unlike [`Transactionable::transaction`], it accepts any error that a
/// [`RowError`] converts into, whatever the driver:
///
/// ```
/// use unidatabase::{Driver, SqlTarget, Transactionable};
/// use unischema::rows::{Entity, RowError, Table, transaction};
///
/// #[derive(Entity)]
/// struct Account {
///     #[field(id)]
///     id: String,
///     balance: i64,
/// }
///
/// enum WithdrawError {
///     Insufficient,
///     Database(RowError),
/// }
///
/// impl From<RowError> for WithdrawError {
///     fn from(error: RowError) -> Self {
///         Self::Database(error)
///     }
/// }
///
/// async fn withdraw<D>(db: &mut D, accounts: Table<Account>) -> Result<(), WithdrawError>
/// where
///     D: Transactionable<Transaction: Driver<Target: SqlTarget>>,
/// {
///     transaction(db, async move |tx| {
///         for mut account in accounts.lock(tx, Account::ID.eq("1")).await? {
///             if account.balance < 10 {
///                 return Err(WithdrawError::Insufficient);
///             }
///             account.balance -= 10;
///             accounts.save(tx, &mut account).await?;
///         }
///         Ok(())
///     })
///     .await
/// }
/// ```
///
/// # Errors
///
/// Returns the error of the callback, or the one from beginning or committing
/// the transaction.
pub async fn transaction<D, T, E, F>(db: &mut D, callback: F) -> Result<T, E>
where
    D: Transactionable,
    T: Send,
    E: From<RowError> + Send,
    F: for<'a> AsyncFnOnce(&'a mut D::Transaction) -> Result<T, E>
        + TransactionCallback<D::Transaction, T, E>,
{
    let result = db
        .transaction(async move |tx| TransactionCallback::call(callback, tx).await.map_err(Abort))
        .await;

    result.map_err(|Abort(error)| error)
}

/// The error of the callback. One of the driver, from the transaction itself,
/// converts into it too.
struct Abort<E>(E);

impl<D: DatabaseError, E: From<RowError>> From<D> for Abort<E> {
    fn from(error: D) -> Self {
        Self(RowError::from(error).into())
    }
}
