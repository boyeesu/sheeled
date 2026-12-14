//! Turning a [GuardrailRequest] into a [GuardrailResponse].
//!
//! The flow is:
//!
//! 1. Gather every text segment in the payload.
//! 2. Detect African personal data and secrets with the engine.
//! 3. Block, redact, or report according to `enforcement`, and return the
//!    findings.
//!
//! There is no policy engine and no destination: Sheeled answers one question —
//! *is there African personal data or a credential in this payload?* — and acts
//! on the answer. Where that payload is going is not Sheeled's concern.

use crate::types::{
    block_code, BlockDetail, FindingSummary, GuardrailAction, GuardrailRequest, GuardrailResponse,
    InputType,
};
use sheeled_core::{EntityKind, Finding, Sensitivity};
use sheeled_engine::{Engine, EngineConfig};
use sheeled_redact::{redact, PseudonymMap, RedactMode, RedactionPolicy};

/// Everything needed to evaluate a payload.
pub struct SheeledGuardrail {
    engine: Engine,
    /// How to redact, when redaction is what happens.
    mode: RedactMode,
    /// Whether a detection blocks, is redacted, or is only reported.
    enforcement: Enforcement,
}

/// How strongly to act when African personal data or a secret is detected.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Enforcement {
    /// Detection rejects the request (action = BLOCKED).
    Block,
    /// Detection redacts instead (action = GUARDRAIL_INTERVENED).
    Redact,
    /// Detection is reported only (action = NONE), for shadow mode.
    Observe,
}

impl SheeledGuardrail {
    pub fn new(engine: Engine, mode: RedactMode, enforcement: Enforcement) -> Self {
        Self {
            engine,
            mode,
            enforcement,
        }
    }

    /// Whether this configuration can do what it says.
    ///
    /// `Redact` + [`RedactMode::Report`] is the one impossible pairing: report
    /// mode never rewrites, so the guardrail would be labelled "redact" while
    /// every payload kept its personal data. That is a fail-open, and it is
    /// silent — the caller sees a 200 and no error, and forwards PII believing
    /// it sanitised. Reject the pair at construction instead.
    ///
    /// Checked here, on the type every surface shares, rather than only at the
    /// CLI flag parser: the server, the library embedder and any future surface
    /// get the same guarantee. The CLI still reports it nicely at startup.
    pub fn validate(mode: RedactMode, enforcement: Enforcement) -> Result<(), String> {
        if enforcement == Enforcement::Redact && mode == RedactMode::Report {
            return Err(
                "--enforcement redact with --mode report is contradictory: report mode never \
                 rewrites, so nothing would be redacted. Use --mode mask|partial|remove|tokenize \
                 to redact, or --enforcement observe to detect without changing traffic."
                    .to_string(),
            );
        }
        Ok(())
    }

    /// A guardrail that refuses to be built in a self-contradictory state.
    pub fn try_new(
        engine: Engine,
        mode: RedactMode,
        enforcement: Enforcement,
    ) -> Result<Self, String> {
        Self::validate(mode, enforcement)?;
        Ok(Self::new(engine, mode, enforcement))
    }

    /// A default guardrail: masking redaction, blocking enforcement.
    pub fn with_engine_config(config: EngineConfig) -> Result<Self, String> {
        Ok(Self::new(
            Engine::new(config),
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

    /// Evaluate a payload: detect, then act.
    pub fn evaluate(&self, req: &GuardrailRequest) -> GuardrailResponse {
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
            return GuardrailResponse::none();
        }

        match self.enforcement {
            Enforcement::Block => {
                let detail = build_block_detail(&all, &summarised);
                GuardrailResponse::blocked(detail.summary.clone(), detail, summarised)
            }
            Enforcement::Redact => self.redacted(req, &texts, &per_text, summarised),
            Enforcement::Observe => GuardrailResponse {
                findings: summarised,
                ..GuardrailResponse::none()
            },
        }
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

        // If nothing was actually rewritten, say so. `RedactMode::Report`
        // deliberately leaves text alone (it reports what *would* be redacted),
        // and a payload whose every finding is Report-mode comes back
        // byte-identical. Claiming GUARDRAIL_INTERVENED then would tell the
        // caller the payload had been sanitised when the PII is still in it —
        // the gateway would forward it believing it was clean.
        //
        // Reporting NONE with findings is the honest answer: nothing was
        // changed, and here is what was found. (ext_proc's `redact_response`
        // has always compared the two and continued when equal; this path did
        // not.)
        if rewritten.iter().zip(texts.iter()).all(|(a, b)| a == b) {
            return GuardrailResponse {
                findings,
                ..GuardrailResponse::none()
            };
        }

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

/// Build the structured, machine-actionable reason a payload was blocked.
///
/// The `code` is derived from *what was found* rather than free text, so a
/// caller gets a stable value to branch on even if the wording changes.
fn build_block_detail(findings: &[Finding], summarised: &[FindingSummary]) -> BlockDetail {
    let mut entities: Vec<String> = summarised.iter().map(|f| f.entity.clone()).collect();
    entities.sort();
    entities.dedup();

    // A credential is the more urgent finding when both are present: it is
    // never legitimately in a prompt, and it is already compromised.
    let has_secret = findings
        .iter()
        .any(|f| matches!(f.sensitivity, Sensitivity::Credential));

    let (code, summary, remedies) = if has_secret {
        (
            block_code::SECRET_DETECTED,
            "a credential or secret was detected",
            vec![
                "remove the credential and rotate it; assume it is compromised".to_string(),
                "inject it server-side at call time instead of pasting it into a prompt"
                    .to_string(),
            ],
        )
    } else {
        (
            block_code::PII_DETECTED,
            "African personal data was detected",
            vec![
                "redact the personal data before sending (sheeled --enforcement redact)"
                    .to_string(),
                "remove the identifier, or replace it with a synthetic value the model can use"
                    .to_string(),
            ],
        )
    };

    BlockDetail {
        code: code.to_string(),
        summary: summary.to_string(),
        entities,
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
        let out = guardrail().evaluate(&req(&["hello world"]));
        assert_eq!(out.action, GuardrailAction::None);
        assert!(out.findings.is_empty());
    }

    #[test]
    fn detects_african_pii_and_blocks_by_default() {
        let out = guardrail().evaluate(&req(&["Customer NIN 13478900989"]));
        assert_eq!(out.action, GuardrailAction::Blocked);
        assert!(out.blocked_reason.is_some());
    }

    #[test]
    fn block_carries_machine_readable_detail() {
        let out = guardrail().evaluate(&req(&["Customer NIN 13478900989"]));
        let d = out.block_detail.expect("block detail present");
        assert_eq!(d.code, crate::types::block_code::PII_DETECTED);
        assert!(d.entities.iter().any(|e| e == "NG_NIN"), "{:?}", d.entities);
        assert!(!d.remedies.is_empty(), "a caller needs a next step");
    }

    #[test]
    fn a_credential_is_reported_as_a_secret() {
        // A key shape, no context: the detector fires on format alone.
        let out = guardrail().evaluate(&req(&["key sk-proj-AbCd1234EfGh5678IjKl9012MnOp"]));
        let d = out.block_detail.expect("block detail present");
        assert_eq!(d.code, crate::types::block_code::SECRET_DETECTED);
        assert!(
            d.entities.iter().any(|e| e == "API_KEY"),
            "{:?}",
            d.entities
        );
    }

    #[test]
    fn report_mode_does_not_claim_to_have_redacted() {
        // Report mode leaves text alone by design. Reporting
        // GUARDRAIL_INTERVENED would tell the caller the payload was sanitised
        // while the identifier is still in it — a gateway would forward it
        // believing it clean. The honest answer is NONE plus findings.
        let g = guardrail()
            .with_enforcement(Enforcement::Redact)
            .with_mode(RedactMode::Report);
        let out = g.evaluate(&req(&["Customer NIN 13478900989"]));
        assert_eq!(
            out.action,
            GuardrailAction::None,
            "nothing was rewritten, so nothing may be claimed",
        );
        assert!(out.texts.is_none(), "no rewrite to hand back");
        assert!(
            !out.findings.is_empty(),
            "the finding must still be reported"
        );
    }

    #[test]
    fn the_contradictory_pairing_is_refused_at_construction() {
        // `redact` promises rewriting; `report` promises not to. Every surface
        // shares this guardrail, so the check lives on the type rather than
        // only on the server's flag parser.
        let err = SheeledGuardrail::validate(RedactMode::Report, Enforcement::Redact)
            .expect_err("redact + report cannot both be honoured");
        assert!(err.contains("contradictory"), "{err}");

        // And the fallible constructor enforces the same rule.
        assert!(
            SheeledGuardrail::try_new(
                Engine::new(EngineConfig::default()),
                RedactMode::Report,
                Enforcement::Redact,
            )
            .is_err(),
            "try_new must reject the pairing too",
        );
    }

    #[test]
    fn every_other_pairing_is_allowed() {
        // Only the one impossible combination is rejected: report mode is a
        // legitimate choice under `block` (block the payload, report why) and
        // under `observe` (detect-only), and `redact` is fine with every mode
        // that actually rewrites.
        for mode in [
            RedactMode::Mask,
            RedactMode::Partial,
            RedactMode::Remove,
            RedactMode::Tokenize,
            RedactMode::Report,
        ] {
            for enforcement in [Enforcement::Block, Enforcement::Observe] {
                SheeledGuardrail::validate(mode, enforcement)
                    .unwrap_or_else(|e| panic!("{enforcement:?} + {mode:?} is valid: {e}"));
            }
            if mode != RedactMode::Report {
                SheeledGuardrail::validate(mode, Enforcement::Redact)
                    .unwrap_or_else(|e| panic!("Redact + {mode:?} is valid: {e}"));
            }
        }
    }

    #[test]
    fn a_redaction_that_changes_nothing_never_claims_to_have_changed_it() {
        // The general rule behind the report-mode test: whatever the mode, the
        // action must agree with what came back. If the text is byte-identical
        // the action may not be GUARDRAIL_INTERVENED.
        for mode in [
            RedactMode::Mask,
            RedactMode::Partial,
            RedactMode::Remove,
            RedactMode::Tokenize,
            RedactMode::Report,
        ] {
            let g = guardrail()
                .with_enforcement(Enforcement::Redact)
                .with_mode(mode);
            let input = "Customer NIN 13478900989";
            let out = g.evaluate(&req(&[input]));

            if out.action == GuardrailAction::GuardrailIntervened {
                let text = &out.texts.as_ref().expect("a rewrite must be returned")[0];
                assert_ne!(
                    text, input,
                    "claimed GUARDRAIL_INTERVENED with {mode:?} but the text is unchanged",
                );
            } else {
                assert!(
                    !out.findings.is_empty(),
                    "a non-intervention on a dirty payload must still report the finding",
                );
            }
        }
    }

    #[test]
    fn redact_mode_rewrites_instead_of_blocking() {
        let g = guardrail().with_enforcement(Enforcement::Redact);
        let out = g.evaluate(&req(&["Customer NIN 13478900989"]));
        assert_eq!(out.action, GuardrailAction::GuardrailIntervened);
        let text = &out.texts.unwrap()[0];
        assert!(text.contains("[NG_NIN]"), "{text}");
        assert!(
            !text.contains("13478900989"),
            "the identifier must be gone: {text}"
        );
    }

    #[test]
    fn observe_mode_reports_without_acting() {
        let g = guardrail().with_enforcement(Enforcement::Observe);
        let out = g.evaluate(&req(&["Customer NIN 13478900989"]));
        assert_eq!(out.action, GuardrailAction::None);
        assert!(!out.findings.is_empty());
    }
}
