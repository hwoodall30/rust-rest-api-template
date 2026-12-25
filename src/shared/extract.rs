//! Extractors that handlers use instead of axum's `Path`, `Query` and `Json`, so every
//! rejection has the usual error shape: a 400 `malformed_request`, or a 413/415 where that is
//! the cause. `ValidQuery` and `ValidJson` also run `#[validate]` rules, and a failure is a 400
//! `validation_failed` that lists each failed field. A handler body only ever sees well-formed
//! input.

use axum::{
    Json,
    extract::{FromRequest, FromRequestParts, Query, Request},
    http::request::Parts,
};
use serde::de::DeserializeOwned;
use validator::Validate;

use crate::shared::error::AppError;

fn validated<T: Validate>(value: T) -> Result<T, AppError> {
    value.validate()?;
    Ok(value)
}

/// Path params. Typed fields (`Uuid`, numbers, enums) are their own validation.
pub struct Path<T>(pub T);

impl<S, T> FromRequestParts<S> for Path<T>
where
    S: Send + Sync,
    T: DeserializeOwned + Send,
{
    type Rejection = AppError;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, AppError> {
        let axum::extract::Path(value) = axum::extract::Path::<T>::from_request_parts(parts, state)
            .await
            .map_err(|r| AppError::from_rejection(r.status(), r.body_text()))?;
        Ok(Self(value))
    }
}

pub struct ValidQuery<T>(pub T);

impl<S, T> FromRequestParts<S> for ValidQuery<T>
where
    S: Send + Sync,
    T: DeserializeOwned + Validate + Send,
{
    type Rejection = AppError;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, AppError> {
        let Query(value) = Query::<T>::from_request_parts(parts, state)
            .await
            .map_err(|r| AppError::from_rejection(r.status(), r.body_text()))?;
        validated(value).map(Self)
    }
}

pub struct ValidJson<T>(pub T);

impl<S, T> FromRequest<S> for ValidJson<T>
where
    S: Send + Sync,
    T: DeserializeOwned + Validate,
{
    type Rejection = AppError;

    async fn from_request(request: Request, state: &S) -> Result<Self, AppError> {
        let Json(value) = Json::<T>::from_request(request, state)
            .await
            .map_err(|r| AppError::from_rejection(r.status(), r.body_text()))?;
        validated(value).map(Self)
    }
}
