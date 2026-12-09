//! Wire types for the LiteLLM Generic Guardrail API.
//!
//! Field names and the action enum mirror LiteLLM's `GenericGuardrailAPIRequest`
//! and the documented response contract exactly.

use serde::{Deserialize, Serialize};

/// Whether the payload being guarded is an inbound request or an outbound
/// response.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum InputType {
    Request,
    Response,
}

/// The request LiteLLM sends to a guardrail.
///
/// Unknown fields are preserved (LiteLLM adds fields over time) rather than
/// rejected, so an older Sheeled keeps working against a newer LiteLLM.
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct GuardrailRequest {
    pub input_type: InputType,

    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub litellm_call_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub litellm_trace_id: Option<String>,

    /// Raw message rows, present when the caller forwarded messages.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub structured_messages: Option<Vec<serde_json::Value>>,

    /// Extracted plain-text segments to inspect.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub texts: Option<Vec<String>>,

    /// Base64 images, if any (not inspected by Sheeled today).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub images: Option<Vec<String>>,

    /// Metadata about the originating request (api key hash, team, etc.).
    #[serde(default)]
    pub request_data: serde_json::Value,

    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub litellm_version: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,

    /// Any further fields LiteLLM sends.
    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

impl GuardrailRequest {
    /// Every text segment worth inspecting.
    pub fn all_texts(&self) -> Vec<String> {
        let mut out = self.texts.clone().unwrap_or_default();

        // If only structured messages were sent, pull the string content out.
        if out.is_empty() {
            if let Some(messages) = &self.structured_messages {
                for m in messages {
                    collect_text(m, &mut out);
                }
            }
        }
        out
    }
}

fn collect_text(value: &serde_json::Value, out: &mut Vec<String>) {
    match value {
        serde_json::Value::String(s) => out.push(s.clone()),
        serde_json::Value::Array(a) => a.iter().for_each(|v| collect_text(v, out)),
        serde_json::Value::Object(o) => {
            // Prefer "content" and "text" fields; recurse otherwise.
            if let Some(c) = o.get("content") {
                collect_text(c, out);
            } else if let Some(t) = o.get("text") {
                collect_text(t, out);
            }
        }
        _ => {}
    }
}

/// What a guardrail tells LiteLLM to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum GuardrailAction {
    /// Nothing to do; pass through unchanged.
    None,
    /// Reject the request.
    Blocked,
    /// Allow, but with modified text (redaction/pseudonymisation).
    GuardrailIntervened,
}

/// The response Sheeled returns to LiteLLM.
///
/// `texts` and `structured_messages` carry rewritten content when the action is
/// `GUARDRAIL_INTERVENED`. `findings` is a Sheeled addition; LiteLLM ignores
/// unknown fields, and it makes the decision auditable.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct GuardrailResponse {
    pub action: GuardrailAction,

    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blocked_reason: Option<String>,

    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub texts: Option<Vec<String>>,

    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub structured_messages: Option<Vec<serde_json::Value>>,

    /// Sheeled's findings, for audit and debugging.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub findings: Vec<FindingSummary>,
}

impl GuardrailResponse {
    pub fn none() -> Self {
        Self {
            action: GuardrailAction::None,
            blocked_reason: None,
            texts: None,
            structured_messages: None,
            findings: Vec::new(),
        }
    }

    pub fn blocked(reason: impl Into<String>, findings: Vec<FindingSummary>) -> Self {
        Self {
            action: GuardrailAction::Blocked,
            blocked_reason: Some(reason.into()),
            texts: None,
            structured_messages: None,
            findings,
        }
    }
}

/// A sanitized, serializable view of a finding for the response.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FindingSummary {
    pub entity: String,
    pub start: usize,
    pub end: usize,
    pub confidence: String,
    pub jurisdiction: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub uncertainty: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_a_litellm_request() {
        let json = r#"{
            "input_type": "request",
            "texts": ["NIN 13478900989"],
            "request_data": {"user_api_key_alias": "team-a"},
            "model": "gpt-4o",
            "unknown_future_field": 42
        }"#;
        let req: GuardrailRequest = serde_json::from_str(json).unwrap();
        assert_eq!(req.input_type, InputType::Request);
        assert_eq!(req.all_texts(), vec!["NIN 13478900989".to_string()]);
        assert!(req.extra.contains_key("unknown_future_field"));
    }

    #[test]
    fn extracts_text_from_structured_messages() {
        let json = r#"{
            "input_type": "request",
            "structured_messages": [
                {"role": "user", "content": "my NIN is 13478900989"},
                {"role": "user", "content": [{"type": "text", "text": "and BVN 22134567890"}]}
            ],
            "request_data": {}
        }"#;
        let req: GuardrailRequest = serde_json::from_str(json).unwrap();
        let texts = req.all_texts();
        assert!(texts.iter().any(|t| t.contains("13478900989")));
        assert!(texts.iter().any(|t| t.contains("22134567890")));
    }

    #[test]
    fn action_serialises_as_litellm_expects() {
        assert_eq!(
            serde_json::to_string(&GuardrailAction::None).unwrap(),
            "\"NONE\""
        );
        assert_eq!(
            serde_json::to_string(&GuardrailAction::GuardrailIntervened).unwrap(),
            "\"GUARDRAIL_INTERVENED\""
        );
    }
}
