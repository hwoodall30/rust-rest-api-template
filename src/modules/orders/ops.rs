//! Everything that can be done with orders, from any caller: a route, a background job, a
//! queue consumer. Nothing here knows about HTTP. Ops return `OrderError`, and
//! `handlers.rs` maps that to statuses and codes.
//!
//! - Reads take `impl Executor`: pass `&db` (the pool) or `&mut *tx`.
//! - Writes take `&mut Conn` and never open a transaction themselves. The caller opens it,
//!   passes `&mut tx`, and commits, so ops can be combined into one transaction. Any error
//!   drops the transaction uncommitted, which rolls back everything before it.
//! - Inputs are validated here as well as in `ValidJson`, because callers that are not HTTP
//!   skip the extractor.

use uuid::Uuid;
use validator::{Validate, ValidationErrors};

use super::{
    db,
    types::{Order, OrderDetail, PlaceOrder},
};
use crate::{
    modules::widgets::{self, ops::StockError},
    shared::{
        auth::Caller,
        database::{Conn, DbError, Executor},
    },
};

#[derive(Debug, thiserror::Error)]
pub enum OrderError {
    #[error("order not found")]
    NotFound,
    #[error("order is already cancelled")]
    AlreadyCancelled,
    #[error("request is invalid")]
    Invalid(#[from] ValidationErrors),
    #[error(transparent)]
    Stock(#[from] StockError),
    #[error(transparent)]
    Db(#[from] DbError),
}

/// Callers see their own orders; admins see everyone's. This is access control, so it is
/// decided here, and `db` only applies it.
fn owner_filter(caller: &Caller) -> Option<&str> {
    (!caller.is_admin()).then_some(caller.subject.as_str())
}

/// Takes the stock and records the order. Both writes go in the caller's transaction.
pub async fn place(
    conn: &mut Conn,
    caller: &Caller,
    input: &PlaceOrder,
) -> Result<Order, OrderError> {
    input.validate()?;
    // Stock changes go through `widgets::ops`, which owns the rules for the `widgets` table.
    widgets::ops::take_stock(&mut *conn, input.widget_id, input.quantity).await?;
    Ok(db::create(&mut *conn, &caller.subject, input).await?)
}

pub async fn get(
    db: impl Executor<'_>,
    caller: &Caller,
    id: Uuid,
) -> Result<OrderDetail, OrderError> {
    db::get_detail(db, id, owner_filter(caller))
        .await?
        .ok_or(OrderError::NotFound)
}

/// Cancels a placed order and returns its stock. Both writes go in the caller's transaction.
pub async fn cancel(conn: &mut Conn, caller: &Caller, id: Uuid) -> Result<Order, OrderError> {
    let owner = owner_filter(caller);
    let Some(order) = db::cancel(&mut *conn, id, owner).await? else {
        return Err(if db::exists(&mut *conn, id, owner).await? {
            OrderError::AlreadyCancelled
        } else {
            OrderError::NotFound
        });
    };
    // The foreign key guarantees the widget still exists while this order references it.
    widgets::ops::return_stock(&mut *conn, order.widget_id, order.quantity).await?;
    Ok(order)
}
