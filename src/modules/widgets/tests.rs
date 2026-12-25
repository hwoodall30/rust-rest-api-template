//! Route tests, through the whole app and a real Postgres: see `test_support.rs`.

use axum::{
    Router,
    http::{Method, StatusCode},
};
use serde_json::{Value, json};
use sqlx::PgPool;

use crate::test_support::{ADMIN_TOKEN, app, as_user as user, call};

const MISSING_ID: &str = "3f2b8c1e-5d4a-4c6b-9e7f-0a1b2c3d4e5f";

async fn create(app: &Router, name: &str) -> Value {
    let (status, body) = user(app, Method::POST, "/widgets", Some(json!({ "name": name }))).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    body
}

#[sqlx::test]
async fn health_needs_no_token(db: PgPool) {
    let (status, body) = call(&app(db), Method::GET, "/health", None, None).await;
    assert_eq!((status, body), (StatusCode::OK, json!({ "status": "ok" })));
}

#[sqlx::test]
async fn guarded_routes_refuse_a_missing_or_unknown_token(db: PgPool) {
    let app = app(db);
    for token in [None, Some("forged")] {
        let (status, body) = call(&app, Method::GET, "/widgets", token, None).await;
        assert_eq!(
            (status, body),
            (
                StatusCode::UNAUTHORIZED,
                json!({ "error": { "code": "unauthorized", "message": "Unauthorized" } })
            )
        );
    }
}

#[sqlx::test]
async fn an_unknown_path_is_a_404_even_without_a_token(db: PgPool) {
    let (status, _) = call(&app(db), Method::GET, "/nope", None, None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[sqlx::test]
async fn create_then_update_bumps_the_version(db: PgPool) {
    let app = app(db);
    let created = create(&app, "first").await;
    assert_eq!(created["version"], 1);
    let path = format!("/widgets/{}", created["id"].as_str().unwrap());

    let body = json!({ "name": "second", "version": 1 });
    let (status, updated) = user(&app, Method::PUT, &path, Some(body)).await;
    assert_eq!(status, StatusCode::OK, "{updated}");
    assert_eq!(updated["version"], 2);
    assert_eq!(updated["created_at"], created["created_at"]);

    let (status, fetched) = user(&app, Method::GET, &path, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(fetched["name"], "second");
}

#[sqlx::test]
async fn a_stale_version_is_a_409_and_a_missing_widget_a_404(db: PgPool) {
    let app = app(db);
    let created = create(&app, "first").await;
    let path = format!("/widgets/{}", created["id"].as_str().unwrap());

    let stale = json!({ "name": "again", "version": 7 });
    let (status, body) = user(&app, Method::PUT, &path, Some(stale.clone())).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["error"]["code"], "stale_version");

    let missing = format!("/widgets/{MISSING_ID}");
    let (status, body) = user(&app, Method::PUT, &missing, Some(stale)).await;
    assert_eq!(
        (status, body),
        (
            StatusCode::NOT_FOUND,
            json!({ "error": { "code": "widget_not_found", "message": "widget not found" } })
        )
    );
}

#[sqlx::test]
async fn malformed_input_is_a_400_malformed_request(db: PgPool) {
    let app = app(db);
    let cases = [
        user(&app, Method::GET, "/widgets/not-a-uuid", None).await,
        user(&app, Method::POST, "/widgets", Some(json!({}))).await,
        user(&app, Method::GET, "/widgets?cursor=nope", None).await,
    ];
    for (status, body) in cases {
        assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
        assert_eq!(body["error"]["code"], "malformed_request", "{body}");
        assert!(body["error"]["message"].is_string(), "{body}");
    }
}

#[sqlx::test]
async fn a_broken_rule_is_a_400_naming_each_field(db: PgPool) {
    let app = app(db);
    let body = json!({ "name": "", "stock": -1 });
    let (status, body) = user(&app, Method::POST, "/widgets", Some(body)).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert_eq!(
        body,
        json!({ "error": {
            "code": "validation_failed",
            "message": "request is invalid",
            "fields": { "name": ["length"], "stock": ["range"] },
        } })
    );

    for query in ["limit=0", "limit=501"] {
        let (status, body) = user(&app, Method::GET, &format!("/widgets?{query}"), None).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
        assert_eq!(
            body["error"]["fields"],
            json!({ "limit": ["range"] }),
            "{body}"
        );
    }
}

#[sqlx::test]
async fn list_pages_with_limit_and_cursor(db: PgPool) {
    let app = app(db);
    for name in ["a", "b", "c"] {
        create(&app, name).await;
    }

    let (_, first) = user(&app, Method::GET, "/widgets?limit=2", None).await;
    assert_eq!(first["items"].as_array().map(Vec::len), Some(2));
    let cursor = first["next_cursor"]
        .as_str()
        .expect("a cursor while more remain");

    let path = format!("/widgets?limit=2&cursor={cursor}");
    let (_, second) = user(&app, Method::GET, &path, None).await;
    assert_eq!(second["items"].as_array().map(Vec::len), Some(1));
    assert!(
        second.get("next_cursor").is_none(),
        "the last page has no cursor"
    );
}

#[sqlx::test]
async fn delete_is_admin_only_and_returns_204(db: PgPool) {
    let app = app(db);
    let created = create(&app, "first").await;
    let path = format!("/widgets/{}", created["id"].as_str().unwrap());

    let (status, body) = user(&app, Method::DELETE, &path, None).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body["error"]["code"], "forbidden");

    let (status, _) = call(&app, Method::DELETE, &path, Some(ADMIN_TOKEN), None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);

    let (status, _) = user(&app, Method::GET, &path, None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}
