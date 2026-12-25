//! Every name that ties the server to Postgres and sqlx, outside the modules' `db.rs` files.
//!
//! Handlers, `AppState` and `AppError` use these names, never the sqlx types they alias. To
//! change databases, rewrite this file, each module's `db.rs`, `main.rs`, `migrations/` and the
//! test setup. Handlers stay as they are, except where the new store promises less (for
//! example, no multi-table transactions).
//!
//! Named `database` rather than `db` so that `crate::shared::database` (shared) and `super::db` (one
//! module's queries) never get mixed up.

/// The connection pool. Handlers take it with `State(db): State<Db>`.
pub type Db = sqlx::PgPool;

/// An open transaction from `db.begin().await?`. Pass `&mut *tx` to db functions. Dropping it
/// without `commit()` rolls back, so every early `return` or `?` is safe.
pub type Tx = sqlx::Transaction<'static, sqlx::Postgres>;

/// One connection. A db function that runs several statements takes `&mut Conn`, because an
/// `impl Executor` is used up by its first query. Callers pass `&mut *tx`.
pub type Conn = sqlx::PgConnection;

pub type DbError = sqlx::Error;
pub type DbResult<T> = Result<T, DbError>;

/// Anything a single query can run on: `&Db` (the pool), `&mut *tx` or `&mut *conn`.
/// db functions take `db: impl Executor<'_>` as their first argument.
pub trait Executor<'c>: sqlx::PgExecutor<'c> {}

impl<'c, T: sqlx::PgExecutor<'c>> Executor<'c> for T {}

/// The write broke a unique constraint: the thing already exists.
pub fn is_unique_violation(error: &DbError) -> bool {
    matches!(error, sqlx::Error::Database(e) if e.is_unique_violation())
}

/// The write broke a foreign key: it references a missing row, or a row it would delete is
/// still referenced.
pub fn is_foreign_key_violation(error: &DbError) -> bool {
    matches!(error, sqlx::Error::Database(e) if e.is_foreign_key_violation())
}
