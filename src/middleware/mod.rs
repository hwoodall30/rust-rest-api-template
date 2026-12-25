//! All middleware logic: one file per concern, and `apply`, the one place the global stack and
//! its order are defined.
//!
//! - Global middleware (every request) is added to `apply`, never layered anywhere else.
//! - Route-group middleware (such as `guards::require_auth` behind the auth line) is defined here
//!   and attached with `route_layer` where the group is built: `app.rs`, or a module's
//!   `router()` when only that module needs it.
//! - Middleware that fails returns `AppError`, so every refusal has the usual `{ "error": { code, message } }` shape.
//! - Guards, both the auth-line middleware and the per-handler `Caller` and `Admin` extractors,
//!   live together in `guards.rs`.

mod cors;
pub mod guards;
mod panic;
mod request_id;
mod timeout;
mod trace;

#[cfg(test)]
mod tests;

use axum::{
    Router,
    extract::DefaultBodyLimit,
    http::header::{AUTHORIZATION, COOKIE, SET_COOKIE},
    middleware::from_fn_with_state,
};
use tower::ServiceBuilder;
use tower_http::{compression::CompressionLayer, sensitive_headers::SetSensitiveHeadersLayer};

pub use guards::require_auth;

use crate::config::HttpConfig;

/// Wraps the finished router (all routes, fallback and state) in the global stack.
pub fn apply(router: Router, config: &HttpConfig) -> Router {
    // Outermost first: a request passes down this list to the handler, and the response passes
    // back up it. Each position is deliberate; read the comment before moving one.
    let stack = ServiceBuilder::new()
        // Before tracing, so credentials never reach a log line.
        .layer(SetSensitiveHeadersLayer::new([
            AUTHORIZATION,
            COOKIE,
            SET_COOKIE,
        ]))
        // Before tracing, so the span carries the id.
        .layer(request_id::set())
        .layer(trace::layer())
        // Inside tracing, outside everything that can fail, so every response carries the id.
        .layer(request_id::propagate())
        // Turns a panic below into a logged 500 instead of a dropped connection.
        .layer(panic::layer())
        // Outside the auth line, so a browser's preflight `OPTIONS` needs no token.
        .layer(cors::layer(&config.cors_allowed_origins))
        .layer(CompressionLayer::new())
        .layer(from_fn_with_state(config.request_timeout, timeout::enforce))
        // Read by the body extractors; a larger body is a 413.
        .layer(DefaultBodyLimit::max(config.body_limit_bytes));
    router.layer(stack)
}
