//! What every route test shares: the whole app over a real database, and one way to call it.
//!
//! Tests use `#[sqlx::test]`, which creates a fresh database per test, applies `migrations/`,
//! and passes in its pool. Only the token verifier is doubled. A new module needs nothing here.

use std::sync::Arc;

use axum::{
    Router,
    body::Body,
    http::{Method, Request, StatusCode, header},
};
use http_body_util::BodyExt;
use serde_json::Value;
use tower::ServiceExt;

use crate::{
    app::build_router,
    config::HttpConfig,
    shared::{
        auth::{ADMIN_ROLE, StaticTokenVerifier},
        database::Db,
    },
    state::AppState,
};

pub const USER_TOKEN: &str = "user-token";
pub const OTHER_USER_TOKEN: &str = "other-user-token";
pub const ADMIN_TOKEN: &str = "admin-token";

pub fn app(db: Db) -> Router {
    let verifier = StaticTokenVerifier::default()
        .with(USER_TOKEN, "user", &[])
        .with(OTHER_USER_TOKEN, "other-user", &[])
        .with(ADMIN_TOKEN, "admin", &[ADMIN_ROLE]);
    let state = AppState {
        db,
        verifier: Arc::new(verifier),
    };
    build_router(state, &HttpConfig::default())
}

/// One request; the status and the JSON body (`Null` when the body is empty).
pub async fn call(
    app: &Router,
    method: Method,
    path: &str,
    token: Option<&str>,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let mut request = Request::builder().method(method).uri(path);
    if let Some(token) = token {
        request = request.header(header::AUTHORIZATION, format!("Bearer {token}"));
    }
    let request = match body {
        Some(body) => request
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(body.to_string())),
        None => request.body(Body::empty()),
    };
    let response = app.clone().oneshot(request.unwrap()).await.unwrap();
    let status = response.status();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

/// The same request as the regular user.
pub async fn as_user(
    app: &Router,
    method: Method,
    path: &str,
    body: Option<Value>,
) -> (StatusCode, Value) {
    call(app, method, path, Some(USER_TOKEN), body).await
}
