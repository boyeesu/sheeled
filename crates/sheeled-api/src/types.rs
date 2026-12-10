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

    /// The caller's inbound HTTP headers, as forwarded by the gateway.
    ///
    /// LiteLLM sends these **in the body** (its `request_headers` field), not as
    /// HTTP headers on its own call — so a destination header set by a client
    /// arrives here. Values are only included for headers the guardrail's config
    /// allowlists (`extra_headers`); others arrive as `"[present]"`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub request_headers: Option<serde_json::Value>,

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

    /// The `x-sheeled-destination` value, wherever the gateway put it.
    ///
    /// LiteLLM forwards the caller's headers **in the body** under
    /// `request_headers`, so check there first; a gateway that sets a real HTTP
    /// header is handled by the caller. Returns the raw string (not yet parsed).
    pub fn destination_header(&self) -> Option<String> {
        self.header("x-sheeled-destination")
    }

    /// The `x-sheeled-origin` value, if a caller supplied one.
    ///
    /// The server has a default origin (its startup jurisdiction), but a
    /// multi-country gateway serves traffic with different origins on one
    /// instance — a South African transfer and a Nigerian one hit the same
    /// guardrail. This lets the caller say which jurisdiction the data is being
    /// processed *from*, so the right policy bundle is consulted.
    pub fn origin_header(&self) -> Option<String> {
        self.header("x-sheeled-origin")
    }

    /// Look up one forwarded header by name (case-insensitive), ignoring the
    /// `[present]` marker a gateway sends for headers it did not allowlist.
    fn header(&self, name: &str) -> Option<String> {
        let obj = self.request_headers.as_ref()?.as_object()?;
        for (k, v) in obj {
            if k.eq_ignore_ascii_case(name) {
                if let Some(s) = v.as_str() {
                    if s != "[present]" {
                        return Some(s.trim().to_string());
                    }
                }
            }
        }
        None
    }
}

fn collect_text(value: &serde_json::Value, out: &mut Vec<String>) {
    match value {
        serde_json::Value::String(s) => out.push(s.clone()),
        serde_json::Value::Array(a) => a.iter().for_each(|v| collect_text(v, out)),
        serde_json::Value::Object(o) => {
            // Tool calls carry their arguments as a JSON string — personal data
            // travels there too (an agent looking up a record by NIN).
            if let Some(calls) = o.get("tool_calls").and_then(|c| c.as_array()) {
                for call in calls {
                    if let Some(args) = call
                        .get("function")
                        .and_then(|f| f.get("arguments"))
                        .and_then(|a| a.as_str())
                    {
                        out.push(args.to_string());
                    }
                }
            }
            if let Some(args) = o
                .get("function_call")
                .and_then(|f| f.get("arguments"))
                .and_then(|a| a.as_str())
            {
                out.push(args.to_string());
            }
            // Attachments: inline base64 `file_data` (a CSV/PDF of records).
            if let Some(data) = o.get("file_data").and_then(|v| v.as_str()) {
                match crate::content::decode_attachment(data) {
                    Some(decoded) => out.push(decoded),
                    None => out.push(data.to_string()),
                }
            }
            if let Some(inner) = o.get("file") {
                if let Some(data) = inner.get("file_data").and_then(|v| v.as_str()) {
                    match crate::content::decode_attachment(data) {
                        Some(decoded) => out.push(decoded),
                        None => out.push(data.to_string()),
                    }
                }
            }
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

    /// The structured, machine-actionable reason a payload was blocked.
    ///
    /// `blocked_reason` is the human string a gateway prints; this block is for
    /// the *caller* — a client, an agent, or an LLM — to branch on. It carries a
    /// stable `code`, the transfer pair, the offending entity kinds, the rule
    /// that fired, and a suggested remedy.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub block_detail: Option<BlockDetail>,

    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub texts: Option<Vec<String>>,

    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub structured_messages: Option<Vec<serde_json::Value>>,

    /// Sheeled's findings, for audit and debugging.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub findings: Vec<FindingSummary>,
}

/// A structured description of why a payload was blocked, for a machine caller.
///
/// The design goal: an agent that receives this can decide what to do next
/// without parsing prose — retry with consent, redact, route to a local model,
/// or stop. Fields are additive; new `code` values may appear over time, so a
/// caller should treat an unknown `code` as "blocked, reason unknown".
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct BlockDetail {
    /// A stable, machine-readable code. See [`block_code`].
    pub code: String,
    /// A one-line human summary (same intent as `blocked_reason`).
    pub summary: String,
    /// The transfer being evaluated, e.g. `{"from":"NG","to":"KE"}`; `to` is
    /// absent when no destination was supplied.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub transfer: Option<TransferPair>,
    /// The entity kinds that triggered the block, deduplicated and sorted.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub entities: Vec<String>,
    /// Where the rule comes from, when known, e.g. `"NDPA 2023 s.43"`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rule: Option<String>,
    /// Machine-actionable next steps, in the order a caller should consider them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub remedies: Vec<String>,
}

/// The jurisdiction pair a transfer decision concerns.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct TransferPair {
    /// Origin jurisdiction code, e.g. `NG`.
    #[serde(rename = "from")]
    pub from: String,
    /// Destination jurisdiction code, e.g. `KE`, when one was supplied.
    #[serde(rename = "to", skip_serializing_if = "Option::is_none")]
    pub to: Option<String>,
}

/// Stable block codes. A caller branches on these; the human strings may change.
pub mod block_code {
    /// A cross-border transfer with no lawful basis (the common case).
    pub const NO_LAWFUL_BASIS: &str = "SHEELED_NO_LAWFUL_BASIS";
    /// Transfer to a jurisdiction that does not offer adequate protection.
    pub const INADEQUATE_DESTINATION: &str = "SHEELED_INADEQUATE_DESTINATION";
    /// Special-category data moving without the higher bar the law requires.
    pub const SPECIAL_CATEGORY_TRANSFER: &str = "SHEELED_SPECIAL_CATEGORY_TRANSFER";
    /// Hard localisation: this jurisdiction forbids the transfer outright.
    pub const LOCALISATION_REQUIRED: &str = "SHEELED_LOCALISATION_REQUIRED";
    /// Blocked for a reason that does not map to a known code.
    pub const OTHER: &str = "SHEELED_BLOCKED";
}

impl GuardrailResponse {
    pub fn none() -> Self {
        Self {
            action: GuardrailAction::None,
            blocked_reason: None,
            block_detail: None,
            texts: None,
            structured_messages: None,
            findings: Vec::new(),
        }
    }

    /// A block, human reason only (no structured detail). Prefer
    /// [`GuardrailResponse::blocked_with_detail`] so a caller can branch.
    pub fn blocked(reason: impl Into<String>, findings: Vec<FindingSummary>) -> Self {
        Self {
            action: GuardrailAction::Blocked,
            blocked_reason: Some(reason.into()),
            block_detail: None,
            texts: None,
            structured_messages: None,
            findings,
        }
    }

    /// A block carrying both the human reason and the structured detail.
    pub fn blocked_with_detail(
        reason: impl Into<String>,
        detail: BlockDetail,
        findings: Vec<FindingSummary>,
    ) -> Self {
        Self {
            action: GuardrailAction::Blocked,
            blocked_reason: Some(reason.into()),
            block_detail: Some(detail),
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
    fn reads_destination_from_forwarded_request_headers() {
        let json = r#"{
            "input_type": "request",
            "texts": ["NIN 13478900989"],
            "request_data": {},
            "request_headers": {"x-sheeled-destination": "KE", "user-agent": "x"}
        }"#;
        let req: GuardrailRequest = serde_json::from_str(json).unwrap();
        assert_eq!(req.destination_header().as_deref(), Some("KE"));
    }

    #[test]
    fn ignores_a_stripped_header_value() {
        // A gateway that did not allowlist the header sends "[present]".
        let json = r#"{
            "input_type": "request",
            "texts": ["x"],
            "request_data": {},
            "request_headers": {"x-sheeled-destination": "[present]"}
        }"#;
        let req: GuardrailRequest = serde_json::from_str(json).unwrap();
        assert_eq!(req.destination_header(), None);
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
