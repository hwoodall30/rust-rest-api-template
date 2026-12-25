//! The whole route table. Middleware is defined in `crate::middleware`; this file only decides
//! which route groups sit behind the auth line, then hands the finished router to
//! `middleware::apply` for the global stack.

use axum::{Json, Router, routing::get};
use serde_json::{Value, json};

use crate::{config::HttpConfig, middleware, modules, shared::error::AppError, state::AppState};

pub fn build_router(state: AppState, http: &HttpConfig) -> Router {
    // Above the auth line: public routes.
    let open = Router::new().route("/health", get(health));

    // Below the auth line: every route merged here needs a verified caller. A new module goes
    // here unless it has a reason to be public.
    let guarded = Router::new()
        .merge(modules::widgets::router())
        .merge(modules::orders::router())
        // route_layer, not layer: an unknown path stays a 404 rather than a 401.
        .route_layer(axum::middleware::from_fn_with_state(
            state.verifier.clone(),
            middleware::require_auth,
        ));

    let router = Router::new()
        .merge(open)
        .merge(guarded)
        .fallback(not_found)
        .with_state(state);

    // Last, so the global stack wraps every route and the fallback.
    middleware::apply(router, http)
}

async fn health() -> Json<Value> {
    Json(json!({ "status": "ok" }))
}

async fn not_found() -> AppError {
    AppError::not_found("route_not_found", "Not Found")
}
