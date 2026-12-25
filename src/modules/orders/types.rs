//! Every type the orders feature owns.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;
use validator::Validate;

/// Stored as `TEXT`, constrained by a `CHECK` in the migration.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, sqlx::Type)]
#[sqlx(type_name = "text", rename_all = "lowercase")]
#[serde(rename_all = "lowercase")]
pub enum OrderStatus {
    Placed,
    Cancelled,
}

/// A row of `orders`.
#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct Order {
    pub id: Uuid,
    pub widget_id: Uuid,
    pub quantity: i64,
    pub placed_by: String,
    pub status: OrderStatus,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// An order with the name of its widget: a row of `orders JOIN widgets`.
#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct OrderDetail {
    #[serde(flatten)]
    #[sqlx(flatten)]
    pub order: Order,
    pub widget_name: String,
}

#[derive(Debug, Deserialize, Validate)]
pub struct PlaceOrder {
    pub widget_id: Uuid,
    #[validate(range(min = 1, max = 10_000))]
    pub quantity: i64,
}
