//! Data access for widgets. One function per query.
//!
//! Every function takes `impl Executor`, so a handler passes `&db` (the pool) for a single
//! statement, or `&mut *tx` to run several, from this module or others, in one transaction.
//! Functions report facts (`None`, `false`) and never pick an HTTP status.
//!
//! This module is private to widgets. Other features change widgets through `widgets::ops`,
//! even inside their own transactions (see `orders::ops::place`).

use uuid::Uuid;

use super::types::{CreateWidget, UpdateWidget, Widget};
use crate::shared::{
    database::{DbResult, Executor},
    pagination::Page,
};

pub async fn get(db: impl Executor<'_>, id: Uuid) -> DbResult<Option<Widget>> {
    sqlx::query_as(
        "SELECT id, name, stock, version, created_at, updated_at
         FROM widgets WHERE id = $1",
    )
    .bind(id)
    .fetch_optional(db)
    .await
}

pub async fn exists(db: impl Executor<'_>, id: Uuid) -> DbResult<bool> {
    sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM widgets WHERE id = $1)")
        .bind(id)
        .fetch_one(db)
        .await
}

pub async fn list(
    db: impl Executor<'_>,
    limit: i64,
    cursor: Option<Uuid>,
) -> DbResult<Page<Widget>> {
    let rows = sqlx::query_as(
        "SELECT id, name, stock, version, created_at, updated_at
         FROM widgets
         WHERE $1::uuid IS NULL OR id > $1
         ORDER BY id
         LIMIT $2",
    )
    .bind(cursor)
    .bind(limit + 1)
    .fetch_all(db)
    .await?;
    Ok(Page::from_overfetch(rows, limit, |widget: &Widget| {
        widget.id
    }))
}

pub async fn create(db: impl Executor<'_>, input: &CreateWidget) -> DbResult<Widget> {
    sqlx::query_as(
        "INSERT INTO widgets (name, stock) VALUES ($1, $2)
         RETURNING id, name, stock, version, created_at, updated_at",
    )
    .bind(&input.name)
    .bind(input.stock)
    .fetch_one(db)
    .await
}

/// Writes only while the stored version is `input.version`, atomically. `None` when no row
/// matched: the widget is missing, or someone else changed it first.
pub async fn update(
    db: impl Executor<'_>,
    id: Uuid,
    input: &UpdateWidget,
) -> DbResult<Option<Widget>> {
    sqlx::query_as(
        "UPDATE widgets
         SET name = $2, stock = COALESCE($3, stock), version = version + 1, updated_at = now()
         WHERE id = $1 AND version = $4
         RETURNING id, name, stock, version, created_at, updated_at",
    )
    .bind(id)
    .bind(&input.name)
    .bind(input.stock)
    .bind(input.version)
    .fetch_optional(db)
    .await
}

/// Takes `quantity` from stock, atomically, only while enough remains. `false` when the widget
/// is missing or short; nothing is written then.
pub async fn take_stock(db: impl Executor<'_>, id: Uuid, quantity: i64) -> DbResult<bool> {
    let result = sqlx::query(
        "UPDATE widgets
         SET stock = stock - $2, version = version + 1, updated_at = now()
         WHERE id = $1 AND stock >= $2",
    )
    .bind(id)
    .bind(quantity)
    .execute(db)
    .await?;
    Ok(result.rows_affected() > 0)
}

/// Puts `quantity` back. `false` when the widget is missing.
pub async fn return_stock(db: impl Executor<'_>, id: Uuid, quantity: i64) -> DbResult<bool> {
    let result = sqlx::query(
        "UPDATE widgets
         SET stock = stock + $2, version = version + 1, updated_at = now()
         WHERE id = $1",
    )
    .bind(id)
    .bind(quantity)
    .execute(db)
    .await?;
    Ok(result.rows_affected() > 0)
}

/// `false` when there was nothing to delete. A widget that orders still reference fails with a
/// foreign-key violation, which `AppError` turns into a 409.
pub async fn delete(db: impl Executor<'_>, id: Uuid) -> DbResult<bool> {
    let result = sqlx::query("DELETE FROM widgets WHERE id = $1")
        .bind(id)
        .execute(db)
        .await?;
    Ok(result.rows_affected() > 0)
}
