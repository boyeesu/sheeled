//! An OpenAI-compatible proxy surface.
//!
//! A client points its `base_url` at Sheeled instead of the provider. Sheeled
//! guards the outbound request, forwards it to the configured upstream, then
//! guards the response on the way back. This is the "drop-in base_url swap"
//! integration: the killer feature for low-integration-budget deployments.

use crate::state::AppState;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::Json;
use serde_json::json;
use sheeled_api::types::GuardrailRequest;

/// `POST /v1/chat/completions`
pub async fn chat_completions(
    State(state): State<AppState>,
    headers: axum::http::HeaderMap,
    Json(body): Json<serde_json::Value>,
) -> impl IntoResponse {
    let upstream = match &state.config.upstream_base_url {
        Some(u) => u.clone(),
        None => {
            return (
                StatusCode::SERVICE_UNAVAILABLE,
                Json(json!({
                    "error": {
                        "message": "no upstream configured; set --upstream <url>",
                        "type": "sheeled_configuration_error"
                    }
                })),
            )
                .into_response()
        }
    };

    // 1. Guard the inbound request (this is an outbound-to-provider payload).
    let guard_req: GuardrailRequest = serde_json::from_value(json!({
        "input_type": "request",
        "texts": extract_prompt_texts(&body),
        "request_data": {}
    }))
    .expect("constructed request is valid");

    let destination = headers
        .get("x-sheeled-destination")
        .and_then(|v| v.to_str().ok())
        .and_then(sheeled_core::Jurisdiction::from_code)
        .or_else(|| state.destination());

    let outcome = state.guardrail.evaluate(&guard_req, destination);

    use sheeled_api::types::GuardrailAction;
    if outcome.response.action == GuardrailAction::Blocked {
        return (
            StatusCode::FORBIDDEN,
            Json(json!({
                "error": {
                    "message": outcome
                        .response
                        .blocked_reason
                        .clone()
                        .unwrap_or_else(|| "blocked by Sheeled policy".to_string()),
                    "type": "sheeled_transfer_blocked",
                    "findings": outcome.response.findings,
                }
            })),
        )
            .into_response();
    }

    // 2. Forward upstream.
    let api_key = std::env::var(&state.config.upstream_api_key_env).ok();
    let mut outbound = state
        .http
        .post(format!(
            "{}/v1/chat/completions",
            upstream.trim_end_matches('/')
        ))
        .json(&body);
    if let Some(k) = api_key {
        outbound = outbound.bearer_auth(k);
    }

    let upstream_resp = match outbound.send().await {
        Ok(r) => r,
        Err(e) => {
            return (
                StatusCode::BAD_GATEWAY,
                Json(json!({
                    "error": { "message": format!("upstream request failed: {e}"),
                               "type": "sheeled_upstream_error" }
                })),
            )
                .into_response()
        }
    };

    let status = upstream_resp.status();
    let payload: serde_json::Value = match upstream_resp.json().await {
        Ok(p) => p,
        Err(e) => {
            return (
                StatusCode::BAD_GATEWAY,
                Json(json!({
                    "error": { "message": format!("upstream returned invalid JSON: {e}"),
                               "type": "sheeled_upstream_error" }
                })),
            )
                .into_response()
        }
    };

    // 3. Guard the response on the way back.
    let resp_guard: GuardrailRequest = serde_json::from_value(json!({
        "input_type": "response",
        "texts": extract_completion_text(&payload),
        "request_data": {}
    }))
    .expect("constructed request is valid");
    let resp_outcome = state.guardrail.evaluate(&resp_guard, None);

    if resp_outcome.response.action == GuardrailAction::Blocked {
        return (
            StatusCode::FORBIDDEN,
            Json(json!({
                "error": {
                    "message": resp_outcome.response.blocked_reason
                        .unwrap_or_else(|| "response blocked by Sheeled policy".to_string()),
                    "type": "sheeled_response_blocked"
                }
            })),
        )
            .into_response();
    }

    (status, Json(payload)).into_response()
}

/// Pull the user/system message strings out of an OpenAI chat body.
fn extract_prompt_texts(body: &serde_json::Value) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(messages) = body.get("messages").and_then(|m| m.as_array()) {
        for m in messages {
            match m.get("content") {
                Some(serde_json::Value::String(s)) => out.push(s.clone()),
                Some(serde_json::Value::Array(parts)) => {
                    for p in parts {
                        if let Some(t) = p.get("text").and_then(|t| t.as_str()) {
                            out.push(t.to_string());
                        }
                    }
                }
                _ => {}
            }
        }
    }
    out
}

/// Pull the assistant text out of an OpenAI chat completion response.
fn extract_completion_text(body: &serde_json::Value) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(choices) = body.get("choices").and_then(|c| c.as_array()) {
        for c in choices {
            if let Some(s) = c
                .get("message")
                .and_then(|m| m.get("content"))
                .and_then(|t| t.as_str())
            {
                out.push(s.to_string());
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_prompt_texts() {
        let body = json!({
            "messages": [
                {"role": "system", "content": "be brief"},
                {"role": "user", "content": [
                    {"type": "text", "text": "my NIN is 13478900989"}
                ]}
            ]
        });
        let texts = extract_prompt_texts(&body);
        assert_eq!(texts.len(), 2);
        assert!(texts[1].contains("13478900989"));
    }

    #[test]
    fn extracts_completion_text() {
        let body = json!({
            "choices": [{"message": {"role": "assistant", "content": "hello"}}]
        });
        assert_eq!(extract_completion_text(&body), vec!["hello".to_string()]);
    }
}
