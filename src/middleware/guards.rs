//! Who may call a route. Three guards, all over the same `TokenVerifier`:
//!
//! - `require_auth`, the middleware behind the auth line in `app.rs`: default-deny for every
//!   route below it.
//! - `Caller`, an extractor: the handler needs to know who is calling.
//! - `Admin`, an extractor: the handler may only run for an admin.
//!
//! The extractors are correct wherever the route is mounted. Below the auth line they reuse the
//! caller the middleware already verified; above it, where nothing ran, they verify the token
//! themselves. Put the guard first in the handler's arguments, so an unauthorized caller gets a
//! 401 or 403 before any validation error describes the route to them.

use std::sync::Arc;

use axum::{
    extract::{FromRef, FromRequestParts, Request, State},
    http::request::Parts,
    middleware::Next,
    response::Response,
};

pub use crate::shared::auth::Caller;
use crate::shared::{
    auth::{TokenVerifier, bearer_token},
    error::AppError,
};

/// The caller already verified for this request, or a fresh verification, which is then cached
/// in the request's extensions so the token is verified at most once.
async fn verified_caller(
    parts: &mut Parts,
    verifier: &dyn TokenVerifier,
) -> Result<Caller, AppError> {
    if let Some(caller) = parts.extensions.get::<Caller>() {
        return Ok(caller.clone());
    }
    let token = bearer_token(&parts.headers).ok_or(AppError::Unauthorized)?;
    let caller = verifier.verify(token).await.ok_or(AppError::Unauthorized)?;
    parts.extensions.insert(caller.clone());
    Ok(caller)
}

pub async fn require_auth(
    State(verifier): State<Arc<dyn TokenVerifier>>,
    request: Request,
    next: Next,
) -> Result<Response, AppError> {
    let (mut parts, body) = request.into_parts();
    verified_caller(&mut parts, verifier.as_ref()).await?;
    Ok(next.run(Request::from_parts(parts, body)).await)
}

impl<S> FromRequestParts<S> for Caller
where
    S: Send + Sync,
    Arc<dyn TokenVerifier>: FromRef<S>,
{
    type Rejection = AppError;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, AppError> {
        let verifier = Arc::<dyn TokenVerifier>::from_ref(state);
        verified_caller(parts, verifier.as_ref()).await
    }
}

/// A verified caller holding the admin role.
pub struct Admin(pub Caller);

impl<S> FromRequestParts<S> for Admin
where
    S: Send + Sync,
    Arc<dyn TokenVerifier>: FromRef<S>,
{
    type Rejection = AppError;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, AppError> {
        let caller = Caller::from_request_parts(parts, state).await?;
        if !caller.is_admin() {
            return Err(AppError::Forbidden);
        }
        Ok(Self(caller))
    }
}
