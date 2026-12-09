//! In-process tests for the HTTP surface.
//!
//! These exercise the router directly (no network) so the LiteLLM contract and
//! the evaluate endpoint stay covered.

use axum::body::Body;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use sheeled_server::state::{AppState, ServerConfig};
use tower::ServiceExt;

fn app() -> axum::Router {
    let state = AppState::new(ServerConfig::default()).expect("state builds");
    sheeled_server::routes::router(state)
}

async fn body_json(resp: axum::response::Response) -> serde_json::Value {
    let bytes = resp.into_body().collect().await.unwrap().to_bytes();
    serde_json::from_slice(&bytes).unwrap()
}

fn post(uri: &str, body: serde_json::Value, dest: Option<&str>) -> Request<Body> {
    let mut b = Request::builder()
        .method("POST")
        .uri(uri)
        .header("content-type", "application/json");
    if let Some(d) = dest {
        b = b.header("x-sheeled-destination", d);
    }
    b.body(Body::from(body.to_string())).unwrap()
}

#[tokio::test]
async fn healthz_ok() {
    let resp = app()
        .oneshot(
            Request::builder()
                .uri("/healthz")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
}

#[tokio::test]
async fn domestic_transfer_passes() {
    let resp = app()
        .oneshot(post(
            "/beta/litellm_basic_guardrail_api",
            serde_json::json!({
                "input_type": "request",
                "texts": ["Customer NIN 13478900989"],
                "request_data": {}
            }),
            Some("NG"),
        ))
        .await
        .unwrap();
    let body = body_json(resp).await;
    assert_eq!(body["action"], "NONE");
    assert!(!body["findings"].as_array().unwrap().is_empty());
}

#[tokio::test]
async fn foreign_transfer_blocks() {
    let resp = app()
        .oneshot(post(
            "/beta/litellm_basic_guardrail_api",
            serde_json::json!({
                "input_type": "request",
                "texts": ["Customer NIN 13478900989"],
                "request_data": {}
            }),
            Some("KE"),
        ))
        .await
        .unwrap();
    let body = body_json(resp).await;
    assert_eq!(body["action"], "BLOCKED");
    assert!(body["blocked_reason"].is_string());
}

#[tokio::test]
async fn domestic_processing_passes() {
    // The server's origin is NG, so NG -> NG is domestic processing and passes.
    // (Nigeria has published no adequacy list, so a foreign destination needs
    // an established basis; that is covered by foreign_transfer_blocks.)
    let resp = app()
        .oneshot(post(
            "/beta/litellm_basic_guardrail_api",
            serde_json::json!({
                "input_type": "request",
                "texts": ["Customer NIN 13478900989"],
                "request_data": {}
            }),
            Some("NG"),
        ))
        .await
        .unwrap();
    let body = body_json(resp).await;
    assert_eq!(body["action"], "NONE");
    assert!(!body["findings"].as_array().unwrap().is_empty());
}

#[tokio::test]
async fn evaluate_requires_text() {
    let resp = app()
        .oneshot(post("/evaluate", serde_json::json!({}), None))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
}
