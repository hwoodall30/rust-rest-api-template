//! Orders over HTTP. The rules live in `ops`, so a handler only extracts input, opens the
//! transaction a write needs, calls one op, and picks the response.
//!
//! `From<OrderError> for AppError` below is the one place orders' errors get their HTTP status
//! and `code`.

use axum::{Json, extract::State, http::StatusCode};
use uuid::Uuid;

use super::{
    ops::{self, OrderError},
    types::{Order, OrderDetail, PlaceOrder},
};
use crate::{
    middleware::guards::Caller,
    modules::widgets::ops::StockError,
    shared::{
        database::Db,
        error::{AppError, AppResult},
        extract::{Path, ValidJson},
    },
};

impl From<OrderError> for AppError {
    fn from(error: OrderError) -> Self {
        let message = error.to_string();
        match error {
            OrderError::NotFound => AppError::not_found("order_not_found", message),
            OrderError::AlreadyCancelled => AppError::conflict("order_already_cancelled", message),
            OrderError::Invalid(errors) => AppError::Validation(errors),
            OrderError::Stock(StockError::Insufficient) => {
                AppError::conflict("insufficient_stock", message)
            }
            // A 422, not a 404: the order route exists; the widget it names does not.
            OrderError::Stock(StockError::WidgetNotFound) => {
                AppError::unprocessable("widget_not_found", message)
            }
            OrderError::Stock(StockError::InvalidQuantity) => {
                AppError::bad_request("invalid_quantity", message)
            }
            OrderError::Stock(StockError::Db(e)) | OrderError::Db(e) => AppError::Database(e),
        }
    }
}

pub(super) async fn place(
    State(db): State<Db>,
    caller: Caller,
    ValidJson(input): ValidJson<PlaceOrder>,
) -> AppResult<(StatusCode, Json<Order>)> {
    let mut tx = db.begin().await?;
    let order = ops::place(&mut tx, &caller, &input).await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(order)))
}

pub(super) async fn get_one(
    State(db): State<Db>,
    caller: Caller,
    Path(id): Path<Uuid>,
) -> AppResult<Json<OrderDetail>> {
    Ok(Json(ops::get(&db, &caller, id).await?))
}

pub(super) async fn cancel(
    State(db): State<Db>,
    caller: Caller,
    Path(id): Path<Uuid>,
) -> AppResult<Json<Order>> {
    let mut tx = db.begin().await?;
    let order = ops::cancel(&mut tx, &caller, id).await?;
    tx.commit().await?;
    Ok(Json(order))
}
