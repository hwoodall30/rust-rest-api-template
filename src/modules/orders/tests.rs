//! Route tests for orders, including what the cross-module transactions guarantee.

use axum::{
    Router,
    http::{Method, StatusCode},
};
use serde_json::{Value, json};
use sqlx::PgPool;

use super::{
    ops::{self, OrderError},
    types::PlaceOrder,
};
use crate::{
    modules::widgets::ops::StockError,
    shared::auth::Caller,
    test_support::{ADMIN_TOKEN, OTHER_USER_TOKEN, app, as_user, call},
};

async fn widget(app: &Router, stock: i64) -> String {
    let body = json!({ "name": "gear", "stock": stock });
    let (status, created) = as_user(app, Method::POST, "/widgets", Some(body)).await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    created["id"].as_str().unwrap().to_string()
}

async fn stock(app: &Router, widget_id: &str) -> Value {
    let (_, widget) = as_user(app, Method::GET, &format!("/widgets/{widget_id}"), None).await;
    widget["stock"].clone()
}

async fn place(app: &Router, widget_id: &str, quantity: i64) -> (StatusCode, Value) {
    let body = json!({ "widget_id": widget_id, "quantity": quantity });
    as_user(app, Method::POST, "/orders", Some(body)).await
}

async fn order_count(db: &PgPool) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM orders")
        .fetch_one(db)
        .await
        .unwrap()
}

#[sqlx::test]
async fn placing_an_order_takes_stock_in_the_same_transaction(db: PgPool) {
    let app = app(db);
    let widget_id = widget(&app, 5).await;

    let (status, order) = place(&app, &widget_id, 2).await;
    assert_eq!(status, StatusCode::CREATED, "{order}");
    assert_eq!(order["status"], "placed");
    assert_eq!(order["placed_by"], "user");
    assert_eq!(stock(&app, &widget_id).await, 3);
}

#[sqlx::test]
async fn short_stock_is_a_409_and_writes_nothing(db: PgPool) {
    let app = app(db.clone());
    let widget_id = widget(&app, 1).await;

    let (status, body) = place(&app, &widget_id, 2).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["error"]["code"], "insufficient_stock");
    assert_eq!(stock(&app, &widget_id).await, 1);
    assert_eq!(order_count(&db).await, 0);
}

#[sqlx::test]
async fn an_unknown_widget_is_a_422(db: PgPool) {
    let app = app(db);
    let (status, body) = place(&app, "3f2b8c1e-5d4a-4c6b-9e7f-0a1b2c3d4e5f", 1).await;
    assert_eq!(
        (status, body),
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            json!({ "error": { "code": "widget_not_found", "message": "widget not found" } })
        )
    );
}

#[sqlx::test]
async fn reading_an_order_joins_the_widget_name(db: PgPool) {
    let app = app(db);
    let widget_id = widget(&app, 5).await;
    let (_, order) = place(&app, &widget_id, 1).await;
    let path = format!("/orders/{}", order["id"].as_str().unwrap());

    let (status, detail) = as_user(&app, Method::GET, &path, None).await;
    assert_eq!(status, StatusCode::OK, "{detail}");
    assert_eq!(detail["widget_name"], "gear");
    assert_eq!(detail["quantity"], 1);
}

#[sqlx::test]
async fn orders_are_private_to_their_caller_except_for_admins(db: PgPool) {
    let app = app(db);
    let widget_id = widget(&app, 5).await;
    let (_, order) = place(&app, &widget_id, 1).await;
    let path = format!("/orders/{}", order["id"].as_str().unwrap());

    let (status, body) = call(&app, Method::GET, &path, Some(OTHER_USER_TOKEN), None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(body["error"]["code"], "order_not_found");
    let (status, _) = call(&app, Method::GET, &path, Some(ADMIN_TOKEN), None).await;
    assert_eq!(status, StatusCode::OK);
}

#[sqlx::test]
async fn cancelling_returns_stock_once(db: PgPool) {
    let app = app(db);
    let widget_id = widget(&app, 5).await;
    let (_, order) = place(&app, &widget_id, 2).await;
    let path = format!("/orders/{}/cancel", order["id"].as_str().unwrap());

    let (status, _) = call(&app, Method::POST, &path, Some(OTHER_USER_TOKEN), None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let (status, cancelled) = as_user(&app, Method::POST, &path, None).await;
    assert_eq!(status, StatusCode::OK, "{cancelled}");
    assert_eq!(cancelled["status"], "cancelled");
    assert_eq!(stock(&app, &widget_id).await, 5);

    let (status, body) = as_user(&app, Method::POST, &path, None).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["error"]["code"], "order_already_cancelled");
    assert_eq!(stock(&app, &widget_id).await, 5);
}

#[sqlx::test]
async fn a_widget_with_orders_cannot_be_deleted(db: PgPool) {
    let app = app(db);
    let widget_id = widget(&app, 5).await;
    place(&app, &widget_id, 1).await;

    let path = format!("/widgets/{widget_id}");
    let (status, body) = call(&app, Method::DELETE, &path, Some(ADMIN_TOKEN), None).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["error"]["code"], "still_referenced");
}

/// What a background job does: the same op the route uses, with no HTTP involved.
#[sqlx::test]
async fn ops_run_without_http(db: PgPool) {
    let app = app(db.clone());
    let widget_id = widget(&app, 5).await;
    let system = Caller {
        subject: "system:restock".into(),
        roles: vec![],
    };
    let input = PlaceOrder {
        widget_id: widget_id.parse().unwrap(),
        quantity: 2,
    };

    let mut tx = db.begin().await.unwrap();
    let order = ops::place(&mut tx, &system, &input).await.unwrap();
    tx.commit().await.unwrap();

    assert_eq!(order.placed_by, "system:restock");
    assert_eq!(stock(&app, &widget_id).await, 3);
}

/// Rules hold for callers that skip `ValidJson`: the op validates its own input.
#[sqlx::test]
async fn ops_refuse_invalid_input_and_write_nothing(db: PgPool) {
    let app = app(db.clone());
    let widget_id = widget(&app, 5).await;
    let system = Caller {
        subject: "system".into(),
        roles: vec![],
    };
    let input = PlaceOrder {
        widget_id: widget_id.parse().unwrap(),
        quantity: -3,
    };

    let mut tx = db.begin().await.unwrap();
    let error = ops::place(&mut tx, &system, &input).await.unwrap_err();
    drop(tx);

    assert!(matches!(error, OrderError::Invalid(_)), "{error:?}");
    assert_eq!(stock(&app, &widget_id).await, 5);
    assert_eq!(order_count(&db).await, 0);
}

/// A rule owned by widgets holds even for an op that skips orders' validation.
#[sqlx::test]
async fn widgets_refuse_a_negative_take(db: PgPool) {
    let app = app(db.clone());
    let widget_id = widget(&app, 5).await;

    let mut conn = db.acquire().await.unwrap();
    let result =
        crate::modules::widgets::ops::take_stock(&mut conn, widget_id.parse().unwrap(), -3).await;

    assert!(
        matches!(result, Err(StockError::InvalidQuantity)),
        "{result:?}"
    );
    assert_eq!(stock(&app, &widget_id).await, 5);
}
