//! Turning a [GuardrailRequest] into a [GuardrailResponse].
//!
//! The flow is:
//!
//! 1. Gather every text segment in the payload.
//! 2. Detect PII with the engine.
//! 3. Ask the policy engine whether the data may proceed, using the origin
//!    jurisdiction and an optional destination.
//! 4. Redact, block, or pass through, and report findings.

use crate::types::{
    block_code, BlockDetail, FindingSummary, GuardrailAction, GuardrailRequest, GuardrailResponse,
    InputType, TransferPair,
};
use sheeled_core::{EntityKind, Finding, Jurisdiction};
use sheeled_engine::{Engine, EngineConfig};
use sheeled_policy::{PolicyDecision, PolicyEngine, PolicyInput, RegoPolicyEngine};
use sheeled_redact::{redact, PseudonymMap, RedactMode, RedactionPolicy};

/// Everything needed to evaluate a payload.
pub struct SheeledGuardrail {
    engine: Engine,
    policy: RegoPolicyEngine,
    /// Policy applied when the caller does not supply a destination.
    origin: Jurisdiction,
    /// What to do with detected entities when the payload is permitted.
    mode: RedactMode,
    /// Whether to block on a BLOCK decision or merely flag it.
    enforcement: Enforcement,
}

/// How strongly to act on a policy block.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Enforcement {
    /// A BLOCK decision rejects the request (action = BLOCKED).
    Block,
    /// A BLOCK decision redacts instead (action = GUARDRAIL_INTERVENED).
    Redact,
    /// A BLOCK decision is reported only (action = NONE), for shadow mode.
    Observe,
}

/// The outcome of evaluating a payload.
pub struct GuardrailOutcome {
    pub response: GuardrailResponse,
    pub decision: PolicyDecision,
}

impl SheeledGuardrail {
    pub fn new(
        engine: Engine,
        policy: RegoPolicyEngine,
        origin: Jurisdiction,
        mode: RedactMode,
        enforcement: Enforcement,
    ) -> Self {
        Self {
            engine,
            policy,
            origin,
            mode,
            enforcement,
        }
    }

    /// A default guardrail: Nigeria origin, masking redaction, blocking
    /// enforcement.
    pub fn with_engine_config(config: EngineConfig) -> Result<Self, String> {
        let engine = Engine::new(config);
        let policy = RegoPolicyEngine::embedded().map_err(|e| e.to_string())?;
        Ok(Self::new(
            engine,
            policy,
            Jurisdiction::NG,
            RedactMode::Mask,
            Enforcement::Block,
        ))
    }

    pub fn with_mode(mut self, mode: RedactMode) -> Self {
        self.mode = mode;
        self
    }

    pub fn with_enforcement(mut self, enforcement: Enforcement) -> Self {
        self.enforcement = enforcement;
        self
    }

    pub fn with_origin(mut self, origin: Jurisdiction) -> Self {
        self.origin = origin;
        self
    }

    /// Evaluate a request. `destination` is where the payload would be sent; it
    /// is only meaningful for outbound (`input_type = request`) payloads.
    pub fn evaluate(
        &self,
        req: &GuardrailRequest,
        destination: Option<Jurisdiction>,
    ) -> GuardrailOutcome {
        self.evaluate_with_origin(req, destination, None)
    }

    /// Evaluate a request with an explicit origin override.
    ///
    /// A multi-country gateway serves traffic with different origins on one
    /// instance; `origin` lets the caller say which jurisdiction the data is
    /// being processed *from*, so the correct policy bundle is consulted. When
    /// `None`, the guardrail's configured origin is used.
    pub fn evaluate_with_origin(
        &self,
        req: &GuardrailRequest,
        destination: Option<Jurisdiction>,
        origin: Option<Jurisdiction>,
    ) -> GuardrailOutcome {
        let origin = origin.unwrap_or(self.origin);
        let texts = req.all_texts();

        // Gather findings across all segments.
        let mut per_text: Vec<Vec<Finding>> = Vec::with_capacity(texts.len());
        let mut all: Vec<Finding> = Vec::new();
        for t in &texts {
            let f = self.engine.scan(t);
            all.extend(f.iter().cloned());
            per_text.push(f);
        }

        let summarised: Vec<FindingSummary> = all.iter().map(summarise).collect();

        if all.is_empty() {
            return GuardrailOutcome {
                response: GuardrailResponse::none(),
                decision: PolicyDecision::Allow,
            };
        }

        // Ask policy. Special-category is inferred from the entities present.
        let mut input = PolicyInput::new(origin);
        input.destination_jurisdiction = destination;
        input.entities_present = all.iter().map(|f| f.entity.label().to_string()).collect();
        input.contains_special_category = all
            .iter()
            .any(|f| matches!(f.sensitivity, sheeled_core::Sensitivity::SpecialCategory));
        input.redactable = all.iter().map(|f| f.entity.label().to_string()).collect();

        let decision = self
            .policy
            .evaluate(&input)
            .unwrap_or(PolicyDecision::Allow);

        let response = match (&decision, self.enforcement) {
            (PolicyDecision::Block { reason }, Enforcement::Block) => {
                let detail = build_block_detail(
                    reason,
                    origin,
                    destination,
                    &summarised,
                    input.contains_special_category,
                );
                GuardrailResponse::blocked_with_detail(reason.clone(), detail, summarised)
            }
            (PolicyDecision::Block { .. }, Enforcement::Observe) => GuardrailResponse {
                findings: summarised,
                ..GuardrailResponse::none()
            },
            // Redact on an explicit redact decision, an enforcement override,
            // or whenever the payload is permitted but carries sensitive data.
            (PolicyDecision::RedactThenAllow { .. }, _)
            | (PolicyDecision::Block { .. }, Enforcement::Redact) => {
                self.redacted(req, &texts, &per_text, summarised)
            }
            _ => GuardrailResponse {
                findings: summarised,
                ..GuardrailResponse::none()
            },
        };

        GuardrailOutcome { response, decision }
    }

    fn redacted(
        &self,
        req: &GuardrailRequest,
        texts: &[String],
        per_text: &[Vec<Finding>],
        findings: Vec<FindingSummary>,
    ) -> GuardrailResponse {
        let mut policy = RedactionPolicy::new();
        for e in all_entities() {
            policy.set(e, self.mode);
        }

        let mut map = PseudonymMap::new();
        let rewritten: Vec<String> = texts
            .iter()
            .zip(per_text.iter())
            .map(|(t, f)| redact(t, f, &policy, &mut map))
            .collect();

        // If the caller sent `texts`, return `texts`; otherwise rewrite the
        // structured messages so LiteLLM can write them back.
        let (texts_out, messages_out) = if req.texts.is_some() {
            (Some(rewritten), None)
        } else {
            (
                None,
                req.structured_messages
                    .as_ref()
                    .map(|msgs| rewrite_messages(msgs, &rewritten)),
            )
        };

        GuardrailResponse {
            action: GuardrailAction::GuardrailIntervened,
            blocked_reason: None,
            block_detail: None,
            texts: texts_out,
            structured_messages: messages_out,
            findings,
        }
    }

    /// Whether this guardrail is inspecting an inbound or outbound payload.
    pub fn input_type_of(req: &GuardrailRequest) -> InputType {
        req.input_type
    }
}

/// Best-effort rewrite: replace each plain-string content row with the
/// corresponding redacted text, in order.
fn rewrite_messages(
    messages: &[serde_json::Value],
    rewritten: &[String],
) -> Vec<serde_json::Value> {
    let mut idx = 0usize;
    let mut out = Vec::with_capacity(messages.len());
    for m in messages {
        let mut m = m.clone();
        if let Some(obj) = m.as_object_mut() {
            if obj.get("content").map(|c| c.is_string()).unwrap_or(false) {
                if let Some(new) = rewritten.get(idx) {
                    obj.insert(
                        "content".to_string(),
                        serde_json::Value::String(new.clone()),
                    );
                }
                idx += 1;
            }
        }
        out.push(m);
    }
    out
}

fn summarise(f: &Finding) -> FindingSummary {
    FindingSummary {
        entity: f.entity.label().to_string(),
        start: f.span.start,
        end: f.span.end,
        confidence: format!("{:?}", f.confidence).to_lowercase(),
        jurisdiction: f.jurisdiction.code().to_string(),
        uncertainty: f.uncertainty.as_ref().map(|u| u.note.clone()),
    }
}

/// Build the structured, machine-actionable block detail from the decision.
///
/// The `code` is derived from the situation rather than the free-text reason, so
/// callers get a stable value to branch on even if the human wording changes.
fn build_block_detail(
    reason: &str,
    origin: Jurisdiction,
    destination: Option<Jurisdiction>,
    findings: &[FindingSummary],
    special_category: bool,
) -> BlockDetail {
    let mut entities: Vec<String> = findings.iter().map(|f| f.entity.clone()).collect();
    entities.sort();
    entities.dedup();

    let cross_border = destination.map(|d| d != origin).unwrap_or(false);

    let code = if !cross_border && destination.is_none() {
        // Blocked with no destination at all: not a transfer case.
        block_code::OTHER
    } else if special_category {
        block_code::SPECIAL_CATEGORY_TRANSFER
    } else if reason.contains("localisation") || reason.contains("localization") {
        block_code::LOCALISATION_REQUIRED
    } else if reason.contains("adequate") {
        block_code::INADEQUATE_DESTINATION
    } else if reason.contains("lawful basis") || reason.contains("consent") {
        block_code::NO_LAWFUL_BASIS
    } else {
        block_code::OTHER
    };

    // Remedies, most-preferred first. These are the levers the *deployer* and
    // the *caller* actually have; an agent can try them in order.
    let mut remedies: Vec<String> = Vec::new();
    match code {
        block_code::NO_LAWFUL_BASIS => {
            remedies.push(
                "attach a lawful basis (consent, contract necessity, or a permit) and retry".into(),
            );
            remedies.push(
                "redact the personal data before sending (sheeled --enforcement redact)".into(),
            );
            remedies.push("route the request to a model in the origin jurisdiction".into());
        }
        block_code::INADEQUATE_DESTINATION => {
            remedies.push(
                "send to a jurisdiction Sheeled treats as adequate, or establish safeguards".into(),
            );
            remedies.push("redact the personal data before sending".into());
        }
        block_code::SPECIAL_CATEGORY_TRANSFER => {
            remedies.push("special-category data needs a higher bar than ordinary transfers; do not send in the clear".into());
            remedies.push("redact, or process in-region".into());
        }
        block_code::LOCALISATION_REQUIRED => {
            remedies
                .push("this jurisdiction forbids the transfer; process the data in-region".into());
        }
        _ => {
            remedies.push("review the policy decision and the findings".into());
        }
    }

    BlockDetail {
        code: code.to_string(),
        summary: reason.to_string(),
        transfer: Some(TransferPair {
            from: origin.code().to_string(),
            to: destination.map(|d| d.code().to_string()),
        }),
        entities,
        rule: None, // populated when the policy engine records a citation
        remedies,
    }
}

fn all_entities() -> Vec<EntityKind> {
    sheeled_packs::all_entities()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn guardrail() -> SheeledGuardrail {
        SheeledGuardrail::with_engine_config(EngineConfig::default()).unwrap()
    }

    fn req(texts: &[&str]) -> GuardrailRequest {
        serde_json::from_value(serde_json::json!({
            "input_type": "request",
            "texts": texts,
            "request_data": {}
        }))
        .unwrap()
    }

    #[test]
    fn clean_payload_passes_through() {
        let out = guardrail().evaluate(&req(&["hello world"]), Some(Jurisdiction::NG));
        assert_eq!(out.response.action, GuardrailAction::None);
    }

    #[test]
    fn domestic_pii_proceeds_with_findings() {
        let out = guardrail().evaluate(&req(&["NIN 13478900989"]), Some(Jurisdiction::NG));
        // Domestic processing is allowed; findings are still reported.
        assert_eq!(out.response.action, GuardrailAction::None);
        assert!(!out.response.findings.is_empty());
    }

    #[test]
    fn foreign_transfer_is_blocked() {
        // Nigeria -> Kenya with no basis must block under NDPA s.43.
        let out = guardrail().evaluate(&req(&["NIN 13478900989"]), Some(Jurisdiction::KE));
        assert_eq!(out.response.action, GuardrailAction::Blocked);
        assert!(out.response.blocked_reason.is_some());
    }

    #[test]
    fn block_carries_machine_readable_detail() {
        let out = guardrail().evaluate(&req(&["NIN 13478900989"]), Some(Jurisdiction::KE));
        let d = out.response.block_detail.expect("block detail present");
        assert_eq!(d.code, crate::types::block_code::NO_LAWFUL_BASIS);
        let t = d.transfer.expect("transfer pair present");
        assert_eq!(t.from, "NG");
        assert_eq!(t.to.as_deref(), Some("KE"));
        assert!(d.entities.iter().any(|e| e == "NG_NIN"), "{:?}", d.entities);
        assert!(!d.remedies.is_empty(), "a caller needs a next step");
    }

    #[test]
    fn foreign_transfer_can_be_redacted_instead() {
        let g = guardrail().with_enforcement(Enforcement::Redact);
        let out = g.evaluate(&req(&["NIN 13478900989"]), Some(Jurisdiction::KE));
        assert_eq!(out.response.action, GuardrailAction::GuardrailIntervened);
        assert!(out.response.texts.unwrap()[0].contains("[NG_NIN]"));
    }

    #[test]
    fn observe_mode_never_blocks() {
        let g = guardrail().with_enforcement(Enforcement::Observe);
        let out = g.evaluate(&req(&["NIN 13478900989"]), Some(Jurisdiction::KE));
        assert_eq!(out.response.action, GuardrailAction::None);
        assert!(!out.response.findings.is_empty());
    }
}
