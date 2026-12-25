//! What other features and background jobs may do to widgets. This is the module's public
//! API: `db` is private, so the rules here hold no matter who calls.
//!
//! An op takes `&mut Conn` when it runs several statements, so the caller decides the
//! transaction: pass `&mut tx` to run it alongside other work. It returns `StockError`,
//! never an HTTP status; each caller maps that to its own errors.

use uuid::Uuid;

use super::db;
use crate::shared::database::{Conn, DbError};

#[derive(Debug, thiserror::Error)]
pub enum StockError {
    #[error("widget not found")]
    WidgetNotFound,
    #[error("not enough stock")]
    Insufficient,
    #[error("quantity must be positive")]
    InvalidQuantity,
    #[error(transparent)]
    Db(#[from] DbError),
}

/// Takes `quantity` from stock, atomically, only while enough remains. Nothing is written on
/// an error.
pub async fn take_stock(conn: &mut Conn, id: Uuid, quantity: i64) -> Result<(), StockError> {
    // A negative take would add stock, so the rule lives here rather than in each caller.
    if quantity <= 0 {
        return Err(StockError::InvalidQuantity);
    }
    if db::take_stock(&mut *conn, id, quantity).await? {
        return Ok(());
    }
    // The conditional write missed. One more query tells the caller why.
    Err(if db::exists(&mut *conn, id).await? {
        StockError::Insufficient
    } else {
        StockError::WidgetNotFound
    })
}

/// Puts `quantity` back into stock.
pub async fn return_stock(conn: &mut Conn, id: Uuid, quantity: i64) -> Result<(), StockError> {
    if quantity <= 0 {
        return Err(StockError::InvalidQuantity);
    }
    if db::return_stock(&mut *conn, id, quantity).await? {
        Ok(())
    } else {
        Err(StockError::WidgetNotFound)
    }
}
