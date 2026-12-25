//! Data access for orders. One function per query; see `widgets::db` for the conventions.
//! Private to orders: other features and jobs go through `orders::ops`.
//!
//! `owner` narrows a query to one caller's orders; `None` means any order (admins). Choosing
//! it is access control, so `ops` decides and this layer only applies it.

use uuid::Uuid;

use super::types::{Order, OrderDetail, PlaceOrder};
use crate::shared::database::{DbResult, Executor};

pub async fn create(db: impl Executor<'_>, placed_by: &str, input: &PlaceOrder) -> DbResult<Order> {
    sqlx::query_as(
        "INSERT INTO orders (widget_id, quantity, placed_by) VALUES ($1, $2, $3)
         RETURNING id, widget_id, quantity, placed_by, status, created_at, updated_at",
    )
    .bind(input.widget_id)
    .bind(input.quantity)
    .bind(placed_by)
    .fetch_one(db)
    .await
}

/// A read across two modules' tables. Reading another module's table in a join is fine;
/// writing to it is not (that goes through its own `ops`).
pub async fn get_detail(
    db: impl Executor<'_>,
    id: Uuid,
    owner: Option<&str>,
) -> DbResult<Option<OrderDetail>> {
    sqlx::query_as(
        "SELECT o.id, o.widget_id, o.quantity, o.placed_by, o.status, o.created_at,
                o.updated_at, w.name AS widget_name
         FROM orders o
         JOIN widgets w ON w.id = o.widget_id
         WHERE o.id = $1 AND ($2::text IS NULL OR o.placed_by = $2)",
    )
    .bind(id)
    .bind(owner)
    .fetch_optional(db)
    .await
}

pub async fn exists(db: impl Executor<'_>, id: Uuid, owner: Option<&str>) -> DbResult<bool> {
    sqlx::query_scalar(
        "SELECT EXISTS (
             SELECT 1 FROM orders WHERE id = $1 AND ($2::text IS NULL OR placed_by = $2)
         )",
    )
    .bind(id)
    .bind(owner)
    .fetch_one(db)
    .await
}

/// Moves a placed order to cancelled, atomically. `None` when no placed order matched: it is
/// missing, someone else's, or already cancelled.
pub async fn cancel(
    db: impl Executor<'_>,
    id: Uuid,
    owner: Option<&str>,
) -> DbResult<Option<Order>> {
    sqlx::query_as(
        "UPDATE orders
         SET status = 'cancelled', updated_at = now()
         WHERE id = $1 AND status = 'placed' AND ($2::text IS NULL OR placed_by = $2)
         RETURNING id, widget_id, quantity, placed_by, status, created_at, updated_at",
    )
    .bind(id)
    .bind(owner)
    .fetch_optional(db)
    .await
}
