//! Widgets: the example feature. Copy this folder to start a new one.
//!
//! - `types`    every type the feature owns: the row, request bodies, queries, responses.
//! - `db`       data access. Takes an executor, returns `DbResult`, knows nothing of HTTP.
//!   Private: only widgets reads and writes the `widgets` table from Rust.
//! - `ops`      the operations other features and background jobs may call, with the rules
//!   that must hold however they are called. Returns `StockError`, knows nothing of HTTP.
//! - `handlers` route logic. Extracts input, calls `db` or `ops`, decides the status code.
//!
//! Other features use `types` and `ops`. `db` and `handlers` stay private to this folder.
//! Widgets depends on no other feature.

mod db;
mod handlers;
pub mod ops;
pub mod types;

#[cfg(test)]
mod tests;

use axum::{Router, routing::get};

use crate::state::AppState;

/// Every route this feature serves, with its full path.
pub fn router() -> Router<AppState> {
    Router::new()
        .route("/widgets", get(handlers::list).post(handlers::create))
        .route(
            "/widgets/{id}",
            get(handlers::get_one)
                .put(handlers::update)
                .delete(handlers::delete),
        )
}
