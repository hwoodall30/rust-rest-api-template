//! Orders: the second example feature, showing rules in `ops` and work that spans modules.
//!
//! - `ops` holds every orders operation, for routes and background jobs alike. Placing or
//!   cancelling an order changes stock and `orders` in one transaction: the caller opens it,
//!   the op calls `widgets::ops` for the stock change, and the caller commits.
//! - Reading an order joins `widgets` for its name. A join is a read, so it lives in the db
//!   layer of the module that owns the response: `orders::db`.
//! - Depends on: widgets (through `widgets::ops` and `widgets::types`). Widgets never depends
//!   on orders.

mod db;
mod handlers;
pub mod ops;
pub mod types;

#[cfg(test)]
mod tests;

use axum::{
    Router,
    routing::{get, post},
};

use crate::state::AppState;

/// Every route this feature serves, with its full path.
pub fn router() -> Router<AppState> {
    Router::new()
        .route("/orders", post(handlers::place))
        .route("/orders/{id}", get(handlers::get_one))
        .route("/orders/{id}/cancel", post(handlers::cancel))
}
