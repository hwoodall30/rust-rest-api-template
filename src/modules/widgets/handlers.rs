//! Route logic for widgets. A handler extracts validated input, calls `db`, and turns what it
//! learns into a response or an `AppError`. This is the only layer that picks a status code.
//!
//! Plain CRUD needs no `ops`: these handlers call `db` directly. An operation moves into `ops`
//! when another feature or a background job needs it too.

use axum::{Json, extract::State, http::StatusCode};
use uuid::Uuid;

use super::{
    db,
    types::{CreateWidget, ListWidgetsQuery, UpdateWidget, Widget},
};
use crate::{
    middleware::guards::Admin,
    shared::{
        database::Db,
        error::{AppError, AppResult},
        extract::{Path, ValidJson, ValidQuery},
        pagination::Page,
    },
};

fn not_found() -> AppError {
    AppError::not_found("widget_not_found", "widget not found")
}

pub(super) async fn list(
    State(db): State<Db>,
    ValidQuery(query): ValidQuery<ListWidgetsQuery>,
) -> AppResult<Json<Page<Widget>>> {
    Ok(Json(db::list(&db, query.limit, query.cursor).await?))
}

pub(super) async fn get_one(State(db): State<Db>, Path(id): Path<Uuid>) -> AppResult<Json<Widget>> {
    let widget = db::get(&db, id).await?.ok_or_else(not_found)?;
    Ok(Json(widget))
}

pub(super) async fn create(
    State(db): State<Db>,
    ValidJson(input): ValidJson<CreateWidget>,
) -> AppResult<(StatusCode, Json<Widget>)> {
    let widget = db::create(&db, &input).await?;
    Ok((StatusCode::CREATED, Json(widget)))
}

/// The client echoes the `version` it read, so two editors cannot silently overwrite each
/// other. When the conditional write misses, one more query tells a 404 from a 409.
pub(super) async fn update(
    State(db): State<Db>,
    Path(id): Path<Uuid>,
    ValidJson(input): ValidJson<UpdateWidget>,
) -> AppResult<Json<Widget>> {
    if let Some(widget) = db::update(&db, id, &input).await? {
        return Ok(Json(widget));
    }
    if db::exists(&db, id).await? {
        Err(AppError::conflict(
            "stale_version",
            "widget was changed by someone else; fetch it again",
        ))
    } else {
        Err(not_found())
    }
}

/// Admin-only: the guard comes first, so a regular caller gets a 403 whatever the path holds.
pub(super) async fn delete(
    _admin: Admin,
    State(db): State<Db>,
    Path(id): Path<Uuid>,
) -> AppResult<StatusCode> {
    if db::delete(&db, id).await? {
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err(not_found())
    }
}
