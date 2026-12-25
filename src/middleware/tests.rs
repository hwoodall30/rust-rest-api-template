//! The global stack, tested on a small router of its own: no database needed.

use std::{io::Read, time::Duration};

use axum::{
    Router,
    body::Body,
    http::{Method, Request, StatusCode, header},
    response::Response,
    routing::{get, post},
};
use http_body_util::BodyExt;
use serde::Deserialize;
use serde_json::{Value, json};
use tower::ServiceExt;
use validator::Validate;

use super::apply;
use crate::{config::HttpConfig, shared::extract::ValidJson};

const ALLOWED_ORIGIN: &str = "https://app.example";

#[derive(Deserialize, Validate)]
struct Echo {
    text: String,
}

async fn panicking() -> &'static str {
    panic!("boom")
}

fn app() -> Router {
    let router = Router::new()
        .route("/ok", get(|| async { "ok" }))
        .route("/big", get(|| async { "x".repeat(4096) }))
        .route(
            "/slow",
            get(|| async {
                tokio::time::sleep(Duration::from_secs(5)).await;
                "late"
            }),
        )
        .route("/panic", get(panicking))
        .route(
            "/echo",
            post(|ValidJson(echo): ValidJson<Echo>| async move { echo.text }),
        );
    let config = HttpConfig {
        request_timeout: Duration::from_millis(50),
        body_limit_bytes: 64,
        cors_allowed_origins: vec![ALLOWED_ORIGIN.parse().unwrap()],
    };
    apply(router, &config)
}

async fn send(request: Request<Body>) -> Response {
    app().oneshot(request).await.unwrap()
}

fn get_request(path: &str) -> axum::http::request::Builder {
    Request::builder().method(Method::GET).uri(path)
}

async fn json_body(response: Response) -> Value {
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    serde_json::from_slice(&bytes).unwrap_or(Value::Null)
}

#[tokio::test]
async fn a_request_id_is_generated_and_returned() {
    let response = send(get_request("/ok").body(Body::empty()).unwrap()).await;
    let id = response.headers()["x-request-id"].to_str().unwrap();
    assert!(uuid::Uuid::parse_str(id).is_ok(), "{id}");
}

#[tokio::test]
async fn an_incoming_request_id_is_kept() {
    let request = get_request("/ok")
        .header("x-request-id", "from-the-load-balancer")
        .body(Body::empty())
        .unwrap();
    let response = send(request).await;
    assert_eq!(response.headers()["x-request-id"], "from-the-load-balancer");
}

#[tokio::test]
async fn a_slow_request_is_a_503_with_the_error_shape() {
    let response = send(get_request("/slow").body(Body::empty()).unwrap()).await;
    assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
    assert!(response.headers().contains_key("x-request-id"));
    assert_eq!(
        json_body(response).await,
        json!({ "error": { "code": "timeout", "message": "request timed out" } })
    );
}

#[tokio::test]
async fn a_panic_is_a_500_with_the_error_shape() {
    let response = send(get_request("/panic").body(Body::empty()).unwrap()).await;
    assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(
        json_body(response).await,
        json!({ "error": { "code": "internal", "message": "Internal Server Error" } })
    );
}

#[tokio::test]
async fn a_body_over_the_limit_is_a_413_and_a_wrong_content_type_a_415() {
    let echo = |content_type: &str, body: String| {
        Request::builder()
            .method(Method::POST)
            .uri("/echo")
            .header(header::CONTENT_TYPE, content_type)
            .body(Body::from(body))
            .unwrap()
    };

    let big = json!({ "text": "x".repeat(200) }).to_string();
    let response = send(echo("application/json", big)).await;
    assert_eq!(response.status(), StatusCode::PAYLOAD_TOO_LARGE);
    assert_eq!(
        json_body(response).await["error"]["code"],
        "payload_too_large"
    );

    let small = json!({ "text": "hi" }).to_string();
    let response = send(echo("text/plain", small.clone())).await;
    assert_eq!(response.status(), StatusCode::UNSUPPORTED_MEDIA_TYPE);
    assert_eq!(
        json_body(response).await["error"]["code"],
        "unsupported_media_type"
    );

    let response = send(echo("application/json", small)).await;
    assert_eq!(response.status(), StatusCode::OK);
}

#[tokio::test]
async fn cors_preflight_is_answered_only_for_allowed_origins() {
    let preflight = |origin: &str| {
        Request::builder()
            .method(Method::OPTIONS)
            .uri("/ok")
            .header(header::ORIGIN, origin)
            .header(header::ACCESS_CONTROL_REQUEST_METHOD, "POST")
            .header(header::ACCESS_CONTROL_REQUEST_HEADERS, "authorization")
            .body(Body::empty())
            .unwrap()
    };

    let allowed = send(preflight(ALLOWED_ORIGIN)).await;
    assert_eq!(
        allowed.headers()[header::ACCESS_CONTROL_ALLOW_ORIGIN],
        ALLOWED_ORIGIN
    );

    let refused = send(preflight("https://evil.example")).await;
    assert!(
        !refused
            .headers()
            .contains_key(header::ACCESS_CONTROL_ALLOW_ORIGIN)
    );
}

#[tokio::test]
async fn responses_are_gzipped_when_the_client_accepts_it() {
    let request = get_request("/big")
        .header(header::ACCEPT_ENCODING, "gzip")
        .body(Body::empty())
        .unwrap();
    let response = send(request).await;
    assert_eq!(response.headers()[header::CONTENT_ENCODING], "gzip");

    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    let mut text = String::new();
    flate2::read::GzDecoder::new(&bytes[..])
        .read_to_string(&mut text)
        .unwrap();
    assert_eq!(text, "x".repeat(4096));
}
