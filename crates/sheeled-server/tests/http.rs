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

// ---------------------------------------------------------------------------
// Response-side guarding through the OpenAI-compatible proxy.
//
// The proxy guards the outbound request *and* the reply coming back. The reply
// must be evaluated with the same transfer context as the request: a response
// is data leaving the provider for the caller, so PII the model returns is as
// much a cross-border transfer as PII in the prompt.
//
// This was broken — the response was evaluated with no destination, so every
// reply looked domestic and PII came back unblocked. Nothing covered it, which
// is why it survived. These tests pin both directions.
// ---------------------------------------------------------------------------

/// A minimal OpenAI-compatible upstream that always replies with `text`.
async fn stub_upstream(text: &'static str) -> String {
    use axum::routing::post;
    let app = axum::Router::new().route(
        "/v1/chat/completions",
        post(move || async move {
            axum::Json(serde_json::json!({
                "id": "stub", "object": "chat.completion", "model": "stub",
                "choices": [{"index": 0, "finish_reason": "stop",
                             "message": {"role": "assistant", "content": text}}]
            }))
        }),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    format!("http://{addr}")
}

fn proxy_app(upstream: &str) -> axum::Router {
    let config = ServerConfig {
        upstream_base_url: Some(upstream.to_string()),
        ..ServerConfig::default()
    };
    let state = AppState::new(config).expect("state builds");
    sheeled_server::routes::router(state)
}

fn chat_req(dest: &str) -> Request<Body> {
    Request::builder()
        .method("POST")
        .uri("/v1/chat/completions")
        .header("content-type", "application/json")
        .header("x-sheeled-destination", dest)
        .header("x-sheeled-origin", "NG")
        .body(Body::from(
            serde_json::json!({
                "model": "stub",
                "messages": [{"role": "user", "content": "Summarise the notes."}]
            })
            .to_string(),
        ))
        .unwrap()
}

#[tokio::test]
async fn a_foreign_reply_carrying_pii_is_blocked() {
    // The request is clean; only the model's reply carries PII. Cross-border.
    let upstream = stub_upstream("Customer NIN 13478900989.").await;
    let resp = proxy_app(&upstream).oneshot(chat_req("KE")).await.unwrap();

    assert_eq!(
        resp.status(),
        StatusCode::FORBIDDEN,
        "a reply carrying PII must not cross a border unguarded",
    );
    let body = body_json(resp).await;
    assert_eq!(body["error"]["code"], "SHEELED_NO_LAWFUL_BASIS");
    assert_eq!(body["error"]["stage"], "response");
    let entities = body["error"]["block_detail"]["entities"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    assert!(
        entities.iter().any(|e| e == "NG_NIN"),
        "the block must name what it found: {entities:?}",
    );
}

#[tokio::test]
async fn a_domestic_reply_carrying_pii_is_allowed() {
    // Same reply, but the transfer stays inside the origin jurisdiction.
    let upstream = stub_upstream("Customer NIN 13478900989.").await;
    let resp = proxy_app(&upstream).oneshot(chat_req("NG")).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
}

#[tokio::test]
async fn a_foreign_reply_carrying_a_secret_is_blocked() {
    let upstream = stub_upstream("Use sk-proj-AbCd1234EfGh5678IjKl9012MnOp.").await;
    let resp = proxy_app(&upstream).oneshot(chat_req("KE")).await.unwrap();
    assert_eq!(
        resp.status(),
        StatusCode::FORBIDDEN,
        "a credential in the reply must not cross a border unguarded",
    );
    let body = body_json(resp).await;
    assert_eq!(body["error"]["stage"], "response");
    let entities = body["error"]["block_detail"]["entities"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    assert!(
        entities.iter().any(|e| e == "API_KEY"),
        "the block must name the credential: {entities:?}",
    );
}

#[tokio::test]
async fn a_domestic_reply_carrying_a_secret_is_allowed() {
    // A secret is not personal data, so it is not a *transfer* concern; the
    // policy only bites when the reply leaves the jurisdiction. This is the
    // near-miss that keeps the rule honest.
    let upstream = stub_upstream("Use sk-proj-AbCd1234EfGh5678IjKl9012MnOp.").await;
    let resp = proxy_app(&upstream).oneshot(chat_req("NG")).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
}

#[tokio::test]
async fn a_clean_foreign_reply_passes() {
    let upstream = stub_upstream("The quarterly plan is on track.").await;
    let resp = proxy_app(&upstream).oneshot(chat_req("KE")).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
}
