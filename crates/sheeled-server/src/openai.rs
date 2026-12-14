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

    let response = state.guardrail.evaluate(&guard_req);

    use sheeled_api::types::GuardrailAction;
    if response.action == GuardrailAction::Blocked {
        return (
            StatusCode::FORBIDDEN,
            Json(json!({
                "error": {
                    "message": response
                        .blocked_reason
                        .clone()
                        .unwrap_or_else(|| "blocked by Sheeled".to_string()),
                    // A detection block, not a malformed request — say so, so a
                    // client or agent branches correctly.
                    "type": "sheeled_detection_block",
                    "code": response.block_detail.as_ref().map(|d| d.code.clone()),
                    "block_detail": response.block_detail,
                    "findings": response.findings,
                }
            })),
        )
            .into_response();
    }

    // 1b. A redaction decision must actually reach the model redacted. The
    // guardrail returns the rewritten segments for exactly this case; write them
    // back onto the message rows before forwarding. Without this,
    // `--enforcement redact` silently behaved like `observe` on this surface —
    // the prompt went to the provider with the personal data still in it.
    let body = match response.action {
        GuardrailAction::GuardrailIntervened => match &response.texts {
            Some(rewritten) => {
                let mut rewritten_body = body.clone();
                apply_rewrites(&mut rewritten_body, rewritten);
                rewritten_body
            }
            None => body,
        },
        _ => body,
    };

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
    // The reply is held to the same rule as the prompt: a credential or an
    // African identifier the model *returns* is as much a finding as one the
    // caller sent, and this is the path that would otherwise leak it.
    let resp_guard: GuardrailRequest = serde_json::from_value(json!({
        "input_type": "response",
        "texts": extract_completion_text(&payload),
        "request_data": {}
    }))
    .expect("constructed request is valid");
    let resp_outcome = state.guardrail.evaluate(&resp_guard);

    if resp_outcome.action == GuardrailAction::Blocked {
        return (
            StatusCode::FORBIDDEN,
            Json(json!({
                "error": {
                    "message": resp_outcome.blocked_reason
                        .unwrap_or_else(|| "response blocked by Sheeled".to_string()),
                    "type": "sheeled_detection_block",
                    "code": resp_outcome.block_detail.as_ref().map(|d| d.code.clone()),
                    "block_detail": resp_outcome.block_detail,
                    "stage": "response"
                }
            })),
        )
            .into_response();
    }

    // A redaction decision on the reply means the caller must get the redacted
    // text, not what the provider sent.
    let payload = match resp_outcome.action {
        GuardrailAction::GuardrailIntervened => match &resp_outcome.texts {
            Some(rewritten) => {
                let mut rewritten_payload = payload.clone();
                if let Some(first) = rewritten.first() {
                    if let Some(msg) = rewritten_payload
                        .get_mut("choices")
                        .and_then(|c| c.get_mut(0))
                        .and_then(|c| c.get_mut("message"))
                        .and_then(|m| m.as_object_mut())
                    {
                        msg.insert("content".to_string(), json!(first));
                    }
                }
                rewritten_payload
            }
            None => payload,
        },
        _ => payload,
    };

    (status, Json(payload)).into_response()
}

/// Write rewritten text segments back onto an OpenAI chat body's message rows,
/// in the order [`extract_prompt_texts`] emits them.
///
/// The two must stay in lockstep: this walks the same string-content fields, in
/// the same order, so segment *n* belongs to the *n*th row. A row that carries
/// something other than a plain string (a content-part array, a tool call) is
/// left untouched rather than guessed at — the segments for it are still
/// scanned, and a mismatch here would corrupt the payload rather than leak it.
fn apply_rewrites(body: &mut serde_json::Value, rewritten: &[String]) {
    let mut idx = 0usize;
    let Some(messages) = body.get_mut("messages").and_then(|m| m.as_array_mut()) else {
        return;
    };
    for msg in messages.iter_mut() {
        let Some(obj) = msg.as_object_mut() else {
            continue;
        };
        let is_plain_string = obj.get("content").map(|c| c.is_string()).unwrap_or(false);
        if is_plain_string {
            if let Some(new) = rewritten.get(idx) {
                obj.insert("content".to_string(), json!(new));
            }
            idx += 1;
        }
    }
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
