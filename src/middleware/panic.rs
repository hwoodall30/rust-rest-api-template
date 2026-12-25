//! A panic in a handler becomes a logged 500 with the usual error shape, instead of a dropped
//! connection.

use std::any::Any;

use axum::response::{IntoResponse, Response};
use tower_http::catch_panic::CatchPanicLayer;

use crate::shared::error::AppError;

type PanicHandler = fn(Box<dyn Any + Send + 'static>) -> Response;

pub fn layer() -> CatchPanicLayer<PanicHandler> {
    CatchPanicLayer::custom(on_panic as PanicHandler)
}

fn on_panic(cause: Box<dyn Any + Send + 'static>) -> Response {
    let detail = cause
        .downcast_ref::<String>()
        .map(String::as_str)
        .or_else(|| cause.downcast_ref::<&str>().copied())
        .unwrap_or("non-string panic payload");
    // `AppError::Internal` logs the cause and sends only "Internal Server Error".
    AppError::Internal(anyhow::anyhow!("handler panicked: {detail}")).into_response()
}
