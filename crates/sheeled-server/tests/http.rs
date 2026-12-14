//! In-process tests for the HTTP surface.
//!
//! These exercise the router directly (no network) so the LiteLLM contract and
//! the evaluate endpoint stay covered. There is no destination or transfer
//! concept: detection alone decides.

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

fn post(uri: &str, body: serde_json::Value) -> Request<Body> {
    Request::builder()
        .method("POST")
        .uri(uri)
        .header("content-type", "application/json")
        .body(Body::from(body.to_string()))
        .unwrap()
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
async fn packs_reports_the_entities_each_country_can_emit() {
    // The endpoint is documented as reporting "registered country packs and
    // their entities". It reported only the code, so a caller planning
    // coverage had to read the source. Assert the entities are present and
    // that they agree with what a scan actually produces.
    let resp = app()
        .oneshot(
            Request::builder()
                .uri("/packs")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = body_json(resp).await;
    let packs = body["packs"].as_array().expect("packs is an array");

    let ng = packs
        .iter()
        .find(|p| p["code"] == "NG")
        .expect("the reference pack is registered");
    let ng_entities: Vec<&str> = ng["entities"]
        .as_array()
        .expect("entities are reported")
        .iter()
        .map(|e| e.as_str().unwrap())
        .collect();
    assert!(
        ng_entities.contains(&"NG_NIN"),
        "a NIN is detectable under NG: {ng_entities:?}",
    );

    // Every pack must report at least one entity — an empty list would mean the
    // pack contributes nothing and should not be advertised at all.
    for p in packs {
        let n = p["entities"].as_array().map(|a| a.len()).unwrap_or(0);
        assert!(n > 0, "pack {} advertises no entities", p["code"]);
    }
}

#[tokio::test]
async fn clean_text_passes() {
    let resp = app()
        .oneshot(post(
            "/beta/litellm_basic_guardrail_api",
            serde_json::json!({
                "input_type": "request",
                "texts": ["Summarise our Q3 marketing plan."],
                "request_data": {}
            }),
        ))
        .await
        .unwrap();
    let body = body_json(resp).await;
    assert_eq!(body["action"], "NONE");
}

#[tokio::test]
async fn african_pii_blocks() {
    let resp = app()
        .oneshot(post(
            "/beta/litellm_basic_guardrail_api",
            serde_json::json!({
                "input_type": "request",
                "texts": ["Customer NIN 13478900989"],
                "request_data": {}
            }),
        ))
        .await
        .unwrap();
    let body = body_json(resp).await;
    assert_eq!(body["action"], "BLOCKED");
    assert!(body["blocked_reason"].is_string());
    assert_eq!(body["block_detail"]["code"], "SHEELED_PII_DETECTED");
}

#[tokio::test]
async fn a_credential_blocks() {
    let resp = app()
        .oneshot(post(
            "/beta/litellm_basic_guardrail_api",
            serde_json::json!({
                "input_type": "request",
                "texts": ["key sk-proj-AbCd1234EfGh5678IjKl9012MnOp"],
                "request_data": {}
            }),
        ))
        .await
        .unwrap();
    let body = body_json(resp).await;
    assert_eq!(body["action"], "BLOCKED");
    assert_eq!(body["block_detail"]["code"], "SHEELED_SECRET_DETECTED");
}

#[tokio::test]
async fn evaluate_requires_text() {
    let resp = app()
        .oneshot(post("/evaluate", serde_json::json!({})))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn evaluate_returns_findings() {
    let resp = app()
        .oneshot(post(
            "/evaluate",
            serde_json::json!({ "text": "Customer NIN 13478900989" }),
        ))
        .await
        .unwrap();
    let body = body_json(resp).await;
    assert_eq!(body["count"], 1);
    assert_eq!(body["findings"][0]["entity"], "NG_NIN");
}

// ---------------------------------------------------------------------------
// Response-side guarding through the OpenAI-compatible proxy.
//
// The proxy guards the outbound request *and* the reply coming back. A
// credential or an African identifier the model returns is as much a finding as
// one the caller sent — the guard must not stop at the prompt.
//
// This was once broken: the response was evaluated with no transfer context, so
// every reply looked domestic and PII came back unblocked. With policy removed
// there is no such context to get wrong, but the symmetry is still worth
// pinning: a rule that only looks one way is a rule that leaks.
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

/// A proxy whose enforcement is redaction rather than the default block.
fn redacting_proxy_app(upstream: &str) -> axum::Router {
    let config = ServerConfig {
        upstream_base_url: Some(upstream.to_string()),
        enforcement: sheeled_api::Enforcement::Redact,
        ..ServerConfig::default()
    };
    let state = AppState::new(config).expect("state builds");
    sheeled_server::routes::router(state)
}

/// An upstream that records the last request body it was sent, so a test can
/// assert what the *model* actually received.
async fn recording_upstream(
    reply: &'static str,
) -> (String, std::sync::Arc<std::sync::Mutex<Option<String>>>) {
    use axum::routing::post;
    let seen = std::sync::Arc::new(std::sync::Mutex::new(None));
    let sink = seen.clone();
    let app = axum::Router::new().route(
        "/v1/chat/completions",
        post(move |axum::Json(body): axum::Json<serde_json::Value>| {
            let sink = sink.clone();
            async move {
                *sink.lock().unwrap() = Some(body.to_string());
                axum::Json(serde_json::json!({
                    "id": "stub", "object": "chat.completion", "model": "stub",
                    "choices": [{"index": 0, "finish_reason": "stop",
                                 "message": {"role": "assistant", "content": reply}}]
                }))
            }
        }),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    (format!("http://{addr}"), seen)
}

fn chat_req() -> Request<Body> {
    Request::builder()
        .method("POST")
        .uri("/v1/chat/completions")
        .header("content-type", "application/json")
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
async fn a_reply_carrying_pii_is_blocked() {
    // The request is clean; only the model's reply carries PII.
    let upstream = stub_upstream("Customer NIN 13478900989.").await;
    let resp = proxy_app(&upstream).oneshot(chat_req()).await.unwrap();

    assert_eq!(
        resp.status(),
        StatusCode::FORBIDDEN,
        "a reply carrying PII must not pass unguarded",
    );
    let body = body_json(resp).await;
    assert_eq!(body["error"]["code"], "SHEELED_PII_DETECTED");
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
async fn a_reply_carrying_a_secret_is_blocked() {
    let upstream = stub_upstream("Use sk-proj-AbCd1234EfGh5678IjKl9012MnOp.").await;
    let resp = proxy_app(&upstream).oneshot(chat_req()).await.unwrap();
    assert_eq!(
        resp.status(),
        StatusCode::FORBIDDEN,
        "a credential in the reply must not pass unguarded",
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
async fn a_clean_reply_passes() {
    let upstream = stub_upstream("The quarterly plan is on track.").await;
    let resp = proxy_app(&upstream).oneshot(chat_req()).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
}

// ---------------------------------------------------------------------------
// Redaction through the proxy.
//
// `--enforcement redact` must actually redact. It did not: the proxy handled a
// `Blocked` decision and ignored `GuardrailIntervened`, so the prompt went
// upstream with the personal data intact and the reply came back unredacted.
// The flag promised the opposite of what happened, silently.
// ---------------------------------------------------------------------------

fn chat_req_with(content: &str) -> Request<Body> {
    Request::builder()
        .method("POST")
        .uri("/v1/chat/completions")
        .header("content-type", "application/json")
        .body(Body::from(
            serde_json::json!({
                "model": "stub",
                "messages": [{"role": "user", "content": content}]
            })
            .to_string(),
        ))
        .unwrap()
}

#[tokio::test]
async fn redaction_reaches_the_upstream_redacted() {
    let (upstream, seen) = recording_upstream("Acknowledged.").await;
    let resp = redacting_proxy_app(&upstream)
        .oneshot(chat_req_with("Customer NIN 13478900989"))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);

    let sent = seen.lock().unwrap().clone().expect("upstream was called");
    assert!(
        !sent.contains("13478900989"),
        "the model must not receive the identifier: {sent}",
    );
    assert!(
        sent.contains("[NG_NIN]"),
        "expected a redacted prompt: {sent}"
    );
}

#[tokio::test]
async fn redaction_reaches_the_caller_redacted() {
    let upstream = stub_upstream("Customer NIN 13478900989.").await;
    let resp = redacting_proxy_app(&upstream)
        .oneshot(chat_req())
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);

    let body = body_json(resp).await;
    let content = body["choices"][0]["message"]["content"]
        .as_str()
        .unwrap_or_default()
        .to_string();
    assert!(
        !content.contains("13478900989"),
        "the caller must not receive the identifier: {content}",
    );
    assert!(
        content.contains("[NG_NIN]"),
        "expected a redacted reply: {content}"
    );
}
