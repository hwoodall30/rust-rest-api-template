//! A ceiling on how long any request may run. Written as a small `from_fn` middleware rather
//! than `tower_http::timeout` so the refusal is an `AppError` with the usual error shape.
//!
//! Hitting the ceiling drops the handler's future: work stops at its next `.await`, and an open
//! transaction is rolled back, never committed halfway.

use std::time::Duration;

use axum::{
    extract::{Request, State},
    middleware::Next,
    response::Response,
};

use crate::shared::error::AppError;

pub async fn enforce(
    State(limit): State<Duration>,
    request: Request,
    next: Next,
) -> Result<Response, AppError> {
    tokio::time::timeout(limit, next.run(request))
        .await
        .map_err(|_| AppError::Timeout)
}
