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
        .map(|s| s.trim().to_string())
        .and_then(|s| sheeled_core::Jurisdiction::from_code(&s))
        .or_else(|| state.destination());

    let origin = headers
        .get("x-sheeled-origin")
        .and_then(|v| v.to_str().ok())
        .map(|s| s.trim().to_string())
        .and_then(|s| sheeled_core::Jurisdiction::from_code(&s));

    let outcome = state
        .guardrail
        .evaluate_with_origin(&guard_req, destination, origin);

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
                    // A policy block, not a malformed request — say so, so a
                    // client or agent branches correctly.
                    "type": "sheeled_policy_block",
                    "code": outcome.response.block_detail.as_ref().map(|d| d.code.clone()),
                    "block_detail": outcome.response.block_detail,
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
    //
    // The same transfer context as the request must be carried here. A response
    // is data leaving the provider for the caller, and the policy is
    // transfer-based: evaluating it with no destination makes every response
    // look domestic, so PII the model returns is silently allowed. That is the
    // mirror image of the leak this proxy exists to stop — the request is
    // guarded going out, and the reply must be guarded coming back.
    let resp_guard: GuardrailRequest = serde_json::from_value(json!({
        "input_type": "response",
        "texts": extract_completion_text(&payload),
        "request_data": {}
    }))
    .expect("constructed request is valid");
    let resp_outcome = state
        .guardrail
        .evaluate_with_origin(&resp_guard, destination, origin);

    if resp_outcome.response.action == GuardrailAction::Blocked {
        return (
            StatusCode::FORBIDDEN,
            Json(json!({
                "error": {
                    "message": resp_outcome.response.blocked_reason
                        .unwrap_or_else(|| "response blocked by Sheeled policy".to_string()),
                    "type": "sheeled_policy_block",
                    "code": resp_outcome.response.block_detail.as_ref().map(|d| d.code.clone()),
                    "block_detail": resp_outcome.response.block_detail,
                    "stage": "response"
                }
            })),
        )
            .into_response();
    }

    (status, Json(payload)).into_response()
}

/// Pull every text segment worth inspecting out of an OpenAI chat body.
///
/// PII is PII wherever it sits in the payload, so this walks *all* the places
/// content can hide, not just `content: "..."`:
///
/// - plain string content, and `{type:"text"}` content parts;
/// - **attachments** — `{type:"file"}` / `{type:"input_file"}` with inline
///   `file_data` (base64) or `file_data` as data-URL/plain text — decoded and
///   scanned, because a CSV of customer records is the same PII as pasting it;
/// - **tool calls** — the `function.arguments` JSON a model emits, and the
///   `tool` role's result content fed back in an agent loop;
/// - **images** — `{type:"image_url"}` / base64; we cannot OCR here, so the
///   presence is returned as a marker string so the operator can decide (never
///   silently ignored).
fn extract_prompt_texts(body: &serde_json::Value) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(messages) = body.get("messages").and_then(|m| m.as_array()) {
        for m in messages {
            sheeled_api::content::collect_message_text(m, &mut out);
        }
    }
    out
}

/// Pull the assistant text out of an OpenAI chat completion response.
///
/// Mirrors the request-side walk: string content, content parts, and the
/// `tool_calls` a model emits (a tool call carrying an account number is
/// personal data on the way out, exactly as it is on the way in).
fn extract_completion_text(body: &serde_json::Value) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(choices) = body.get("choices").and_then(|c| c.as_array()) {
        for c in choices {
            let message = match c.get("message") {
                Some(m) => m,
                None => continue,
            };
            sheeled_api::content::collect_message_text(message, &mut out);
            // Streaming deltas carry the same shapes under `delta`.
            if let Some(delta) = c.get("delta") {
                sheeled_api::content::collect_message_text(delta, &mut out);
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

    #[test]
    fn extracts_inline_text_file_attachment() {
        // `file_data` as plain text (no base64) must be scanned.
        let body = json!({
            "messages": [{
                "role": "user",
                "content": [
                    {"type": "text", "text": "analyse this"},
                    {"type": "file", "file": {"filename": "c.csv", "file_data": "NIN 13478900989"}}
                ]
            }]
        });
        let texts = extract_prompt_texts(&body);
        assert!(texts.iter().any(|t| t.contains("13478900989")), "{texts:?}");
    }

    #[test]
    fn decodes_base64_file_attachment() {
        // base64("NIN 13478900989")
        let b64 = "TklOIDEzNDc4OTAwOTg5";
        let body = json!({
            "messages": [{
                "role": "user",
                "content": [
                    {"type": "text", "text": "see attached"},
                    {"type": "file", "file_data": b64}
                ]
            }]
        });
        let texts = extract_prompt_texts(&body);
        assert!(texts.iter().any(|t| t.contains("13478900989")), "{texts:?}");
    }

    #[test]
    fn decodes_data_url_attachment() {
        let body = json!({
            "messages": [{
                "role": "user",
                "content": [
                    {"type": "file", "file_data": "data:text/csv;base64,TklOIDEzNDc4OTAwOTg5"}
                ]
            }]
        });
        let texts = extract_prompt_texts(&body);
        assert!(texts.iter().any(|t| t.contains("13478900989")), "{texts:?}");
    }

    #[test]
    fn extracts_tool_call_arguments() {
        let body = json!({
            "messages": [{
                "role": "assistant",
                "content": null,
                "tool_calls": [{
                    "id": "call_1",
                    "type": "function",
                    "function": {"name": "lookup", "arguments": "{\"nin\":\"13478900989\"}"}
                }]
            }]
        });
        let texts = extract_prompt_texts(&body);
        assert!(texts.iter().any(|t| t.contains("13478900989")), "{texts:?}");
    }

    #[test]
    fn flags_images_rather_than_ignoring_them() {
        let body = json!({
            "messages": [{
                "role": "user",
                "content": [{"type": "image_url", "image_url": {"url": "data:image/png;base64,AAAA"}}]
            }]
        });
        let texts = extract_prompt_texts(&body);
        assert!(
            texts.iter().any(|t| t.contains("image-not-inspected")),
            "{texts:?}"
        );
    }

    #[test]
    fn scans_tool_calls_in_a_completion_response() {
        let body = json!({
            "choices": [{
                "message": {
                    "role": "assistant",
                    "content": null,
                    "tool_calls": [{
                        "function": {"name": "transfer", "arguments": "{\"account\":\"0123456785\"}"}
                    }]
                }
            }]
        });
        let texts = extract_completion_text(&body);
        assert!(texts.iter().any(|t| t.contains("0123456785")), "{texts:?}");
    }
}
