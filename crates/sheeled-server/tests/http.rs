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

/// LiteLLM forwards the caller's headers **in the body** under
/// `request_headers`, not as HTTP headers on its own call. If this path
/// regresses, per-request jurisdiction silently falls back to the server
/// default and every request is judged against the wrong destination — a
/// fail-open in the direction that matters.
#[tokio::test]
async fn destination_from_forwarded_request_headers_blocks() {
    let resp = app()
        .oneshot(post(
            "/beta/litellm_basic_guardrail_api",
            serde_json::json!({
                "input_type": "request",
                "texts": ["Customer NIN 13478900989"],
                "request_data": {},
                "request_headers": {"x-sheeled-destination": "KE"}
            }),
            None,
        ))
        .await
        .unwrap();
    let body = body_json(resp).await;
    assert_eq!(body["action"], "BLOCKED");
    assert_eq!(body["block_detail"]["transfer"]["to"], "KE");
}

/// A header the gateway did not allowlist arrives as `"[present]"`. Treating
/// that literal as a jurisdiction would be worse than ignoring it.
#[tokio::test]
async fn stripped_forwarded_header_is_ignored() {
    let resp = app()
        .oneshot(post(
            "/beta/litellm_basic_guardrail_api",
            serde_json::json!({
                "input_type": "request",
                "texts": ["Customer NIN 13478900989"],
                "request_data": {},
                "request_headers": {"x-sheeled-destination": "[present]"}
            }),
            None,
        ))
        .await
        .unwrap();
    let body = body_json(resp).await;
    assert_eq!(body["action"], "NONE");
}

/// One instance serving several countries consults the policy bundle for the
/// origin the caller declares, so the transfer pair is the caller's, not the
/// server's startup default.
#[tokio::test]
async fn origin_from_forwarded_request_headers_changes_the_decision() {
    let resp = app()
        .oneshot(post(
            "/beta/litellm_basic_guardrail_api",
            serde_json::json!({
                "input_type": "request",
                "texts": ["Customer NIN 13478900989"],
                "request_data": {},
                "request_headers": {
                    "x-sheeled-origin": "ZA",
                    "x-sheeled-destination": "KE"
                }
            }),
            None,
        ))
        .await
        .unwrap();
    let body = body_json(resp).await;
    assert_eq!(body["action"], "BLOCKED");
    assert_eq!(body["block_detail"]["transfer"]["from"], "ZA");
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
