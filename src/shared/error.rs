//! The one error type handlers return, and the one place an error becomes a response.
//!
//! Every error response has the same shape:
//!
//! ```json
//! { "error": { "code": "insufficient_stock", "message": "not enough stock" } }
//! ```
//!
//! `code` is the contract: stable, snake_case, and what clients and tests match on. `message`
//! is for people and may change. A validation failure adds `fields`, mapping each failed field
//! to the codes of the rules it broke:
//!
//! ```json
//! { "error": { "code": "validation_failed", "message": "request is invalid",
//!              "fields": { "quantity": ["range"] } } }
//! ```
//!
//! db functions return `DbResult`, and `?` in a handler turns a `DbError` into
//! `AppError::Database`. A feature's ops return that feature's own error enum, and the
//! feature's handlers turn it into an `AppError` with a `From` impl. That impl is the one place
//! the feature's errors meet HTTP statuses and codes.

use std::fmt;

use axum::{
    Json,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use serde_json::{Map, Value, json};
use validator::{ValidationErrors, ValidationErrorsKind};

use crate::shared::database::{DbError, is_foreign_key_violation, is_unique_violation};

/// A machine-readable `code` and a human-readable `message`.
#[derive(Debug)]
pub struct Problem {
    pub code: &'static str,
    pub message: String,
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("{0}")]
    BadRequest(Problem),
    /// `#[validate]` rules failed: a 400 listing each failed field.
    #[error("request is invalid")]
    Validation(#[from] ValidationErrors),
    #[error("Unauthorized")]
    Unauthorized,
    #[error("Forbidden")]
    Forbidden,
    #[error("{0}")]
    NotFound(Problem),
    #[error("{0}")]
    Conflict(Problem),
    #[error("{0}")]
    UnprocessableEntity(Problem),
    #[error("request body is too large")]
    PayloadTooLarge,
    #[error("{0}")]
    UnsupportedMediaType(String),
    /// The request ran past `HttpConfig::request_timeout`.
    #[error("request timed out")]
    Timeout,
    #[error(transparent)]
    Database(#[from] DbError),
    /// Anything else unexpected: a 500 whose cause is logged, never sent.
    #[error(transparent)]
    Internal(#[from] anyhow::Error),
}

pub type AppResult<T> = Result<T, AppError>;

impl AppError {
    pub fn bad_request(code: &'static str, message: impl Into<String>) -> Self {
        Self::BadRequest(Problem {
            code,
            message: message.into(),
        })
    }

    pub fn not_found(code: &'static str, message: impl Into<String>) -> Self {
        Self::NotFound(Problem {
            code,
            message: message.into(),
        })
    }

    pub fn conflict(code: &'static str, message: impl Into<String>) -> Self {
        Self::Conflict(Problem {
            code,
            message: message.into(),
        })
    }

    pub fn unprocessable(code: &'static str, message: impl Into<String>) -> Self {
        Self::UnprocessableEntity(Problem {
            code,
            message: message.into(),
        })
    }

    /// An axum extractor's rejection, keeping the statuses that mean something other than
    /// "malformed": 413 for a body over the limit, 415 for a missing JSON content type.
    pub fn from_rejection(status: StatusCode, message: String) -> Self {
        match status {
            StatusCode::PAYLOAD_TOO_LARGE => Self::PayloadTooLarge,
            StatusCode::UNSUPPORTED_MEDIA_TYPE => Self::UnsupportedMediaType(message),
            _ => Self::bad_request("malformed_request", message),
        }
    }
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        let (status, code, message) = match &self {
            Self::BadRequest(p) => (StatusCode::BAD_REQUEST, p.code, p.message.clone()),
            Self::Validation(_) => (
                StatusCode::BAD_REQUEST,
                "validation_failed",
                self.to_string(),
            ),
            Self::Unauthorized => (StatusCode::UNAUTHORIZED, "unauthorized", self.to_string()),
            Self::Forbidden => (StatusCode::FORBIDDEN, "forbidden", self.to_string()),
            Self::NotFound(p) => (StatusCode::NOT_FOUND, p.code, p.message.clone()),
            Self::Conflict(p) => (StatusCode::CONFLICT, p.code, p.message.clone()),
            Self::UnprocessableEntity(p) => {
                (StatusCode::UNPROCESSABLE_ENTITY, p.code, p.message.clone())
            }
            Self::PayloadTooLarge => (
                StatusCode::PAYLOAD_TOO_LARGE,
                "payload_too_large",
                self.to_string(),
            ),
            Self::UnsupportedMediaType(m) => (
                StatusCode::UNSUPPORTED_MEDIA_TYPE,
                "unsupported_media_type",
                m.clone(),
            ),
            Self::Timeout => (StatusCode::SERVICE_UNAVAILABLE, "timeout", self.to_string()),
            // Constraint failures are the database answering a question the handler did not
            // ask first: 409 by default. A handler wanting a better code checks beforehand.
            Self::Database(e) if is_unique_violation(e) => (
                StatusCode::CONFLICT,
                "already_exists",
                "already exists".to_string(),
            ),
            Self::Database(e) if is_foreign_key_violation(e) => (
                StatusCode::CONFLICT,
                "still_referenced",
                "conflicts with a related record".to_string(),
            ),
            Self::Database(cause) => {
                tracing::error!(?cause, "database error");
                internal()
            }
            Self::Internal(cause) => {
                tracing::error!(?cause, "unhandled error");
                internal()
            }
        };

        let mut error = json!({ "code": code, "message": message });
        if let Self::Validation(errors) = &self {
            error["fields"] = field_errors(errors);
        }
        (status, Json(json!({ "error": error }))).into_response()
    }
}

fn internal() -> (StatusCode, &'static str, String) {
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        "internal",
        "Internal Server Error".to_string(),
    )
}

/// Each failed field by path (`items[0].quantity` for nested input), with the codes of the
/// rules it broke, such as `length` or `range`.
fn field_errors(errors: &ValidationErrors) -> Value {
    let mut fields = Map::new();
    collect_fields(errors, "", &mut fields);
    Value::Object(fields)
}

fn collect_fields(errors: &ValidationErrors, prefix: &str, out: &mut Map<String, Value>) {
    for (field, kind) in errors.errors() {
        let path = if prefix.is_empty() {
            field.to_string()
        } else {
            format!("{prefix}.{field}")
        };
        match kind {
            ValidationErrorsKind::Field(errs) => {
                let codes = errs.iter().map(|e| Value::from(e.code.as_ref())).collect();
                out.insert(path, Value::Array(codes));
            }
            ValidationErrorsKind::Struct(inner) => collect_fields(inner, &path, out),
            ValidationErrorsKind::List(items) => {
                for (index, inner) in items {
                    collect_fields(inner, &format!("{path}[{index}]"), out);
                }
            }
        }
    }
}
