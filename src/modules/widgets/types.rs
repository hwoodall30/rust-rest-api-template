//! Every type the widgets feature owns. Request types derive `Deserialize + Validate` and are
//! passed straight to `db`; there is no second copy of them to map into.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;
use validator::Validate;

use crate::shared::pagination::PageQuery;

/// A row of `widgets`, and the response body for every route that returns one.
#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct Widget {
    pub id: Uuid,
    pub name: String,
    pub stock: i64,
    /// Optimistic lock: 1 on create, incremented by every write, orders included.
    pub version: i64,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize, Validate)]
pub struct CreateWidget {
    #[validate(length(min = 1, max = 200))]
    pub name: String,
    #[serde(default)]
    #[validate(range(min = 0))]
    pub stock: i64,
}

#[derive(Debug, Deserialize, Validate)]
pub struct UpdateWidget {
    #[validate(length(min = 1, max = 200))]
    pub name: String,
    /// Omitted to leave stock as it is.
    #[validate(range(min = 0))]
    pub stock: Option<i64>,
    /// The version the client last read. A write against any other version is a 409.
    pub version: i64,
}

pub type ListWidgetsQuery = PageQuery;
