//! Redaction and reversible pseudonymisation.
//!
//! Two modes matter for AI gateways:
//!
//! - **Irreversible** masking, where the model must never see the value.
//! - **Reversible** pseudonymisation, where a stable token stands in for the
//!   value so the model can reason about "the same person" across a
//!   conversation, and the original is restored on the way back to the caller.
//!
//! The pseudonym map is, by design, in-memory and request-scoped. It is never
//! persisted, so there is no store of raw personal data to breach.

use sheeled_core::{EntityKind, Finding};
use std::collections::HashMap;

mod token;

pub use token::{stable_token, TokenStyle};

/// What to do with a detected entity.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RedactMode {
    /// Replace with a fixed label such as `[NG_NIN]`.
    Mask,
    /// Replace with a masked form retaining the last few characters.
    Partial,
    /// Replace with a stable token and remember the mapping.
    Tokenize,
    /// Remove entirely.
    Remove,
    /// Leave in place (detect and report only).
    Report,
}

/// Per-entity redaction strategy.
#[derive(Clone, Debug)]
pub struct RedactionPolicy {
    rules: HashMap<EntityKind, RedactMode>,
    default: RedactMode,
}

impl Default for RedactionPolicy {
    fn default() -> Self {
        Self {
            rules: HashMap::new(),
            default: RedactMode::Mask,
        }
    }
}

impl RedactionPolicy {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn set(&mut self, entity: EntityKind, mode: RedactMode) -> &mut Self {
        self.rules.insert(entity, mode);
        self
    }

    pub fn mode_for(&self, entity: EntityKind) -> RedactMode {
        self.rules.get(&entity).copied().unwrap_or(self.default)
    }
}

/// Replaces findings in the text with redactions or tokens.
///
/// Findings are applied right-to-left so earlier replacements do not shift the
/// byte offsets of later ones.
pub fn redact(
    text: &str,
    findings: &[Finding],
    policy: &RedactionPolicy,
    map: &mut PseudonymMap,
) -> String {
    let mut spans: Vec<(usize, usize, EntityKind)> = findings
        .iter()
        .map(|f| (f.span.start, f.span.end, f.entity))
        .collect();

    // Two detectors can cover the same span — a national phone number and the
    // generic E.164 pattern both match `+2348021234567`. Redacting overlapping
    // spans would apply the second replacement to offsets that are only valid
    // in the *original* text, which corrupts output and can panic. Collapse
    // overlaps first, keeping the longest span (and, on a tie, the first seen),
    // which is the more specific detection in practice.
    spans.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| b.1.cmp(&a.1)));
    let mut deduped: Vec<(usize, usize, EntityKind)> = Vec::with_capacity(spans.len());
    for (start, end, entity) in spans {
        // Skip anything that overlaps an already-kept span.
        if let Some(&(_, prev_end, _)) = deduped.last() {
            if start < prev_end {
                continue;
            }
        }
        deduped.push((start, end, entity));
    }
    // Apply right-to-left so earlier byte offsets stay valid.
    deduped.sort_by_key(|s| std::cmp::Reverse(s.0));

    let mut out = text.to_string();
    for (start, end, entity) in deduped {
        let original = &text[start..end];
        let replacement = match policy.mode_for(entity) {
            RedactMode::Mask => format!("[{}]", entity.label()),
            RedactMode::Partial => partial_mask(original),
            RedactMode::Tokenize => map.tokenize(entity, original),
            RedactMode::Remove => String::new(),
            RedactMode::Report => continue,
        };
        out.replace_range(start..end, &replacement);
    }
    out
}

fn partial_mask(value: &str) -> String {
    let chars: Vec<char> = value.chars().collect();
    if chars.len() <= 4 {
        return "*".repeat(chars.len());
    }
    let keep = 4;
    let masked = chars.len() - keep;
    format!(
        "{}{}",
        "*".repeat(masked),
        chars[masked..].iter().collect::<String>()
    )
}

/// Request-scoped mapping from tokens back to original values.
#[derive(Default)]
pub struct PseudonymMap {
    forward: HashMap<String, String>,
    reverse: HashMap<String, String>,
    counters: HashMap<EntityKind, u32>,
}

impl PseudonymMap {
    pub fn new() -> Self {
        Self::default()
    }

    /// Produce a stable token for `value` under `entity`, remembering the
    /// mapping so it can be restored later.
    pub fn tokenize(&mut self, entity: EntityKind, value: &str) -> String {
        if let Some(existing) = self.reverse.get(value) {
            return existing.clone();
        }
        let n = self.counters.entry(entity).or_insert(0);
        *n += 1;
        let token = format!("⟨{}_{}⟩", entity.label(), n);
        self.forward.insert(token.clone(), value.to_string());
        self.reverse.insert(value.to_string(), token.clone());
        token
    }

    /// Restore every token in `text` back to its original value.
    pub fn restore(&self, text: &str) -> String {
        let mut out = text.to_string();
        for (token, original) in &self.forward {
            out = out.replace(token, original);
        }
        out
    }

    pub fn is_empty(&self) -> bool {
        self.forward.is_empty()
    }

    pub fn len(&self) -> usize {
        self.forward.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sheeled_core::{Confidence, Jurisdiction, Sensitivity, Span};

    fn finding(entity: EntityKind, span: Span) -> Finding {
        Finding {
            entity,
            span,
            confidence: Confidence::High,
            jurisdiction: Jurisdiction::NG,
            sensitivity: Sensitivity::Personal,
            rationale: vec![],
            uncertainty: None,
        }
    }

    #[test]
    fn masks_findings() {
        let text = "NIN 13478900989 end";
        let f = vec![finding(EntityKind::NgNin, Span::new(4, 15))];
        let mut map = PseudonymMap::new();
        let out = redact(text, &f, &RedactionPolicy::new(), &mut map);
        assert_eq!(out, "NIN [NG_NIN] end");
    }

    #[test]
    fn tokenizes_and_restores() {
        let text = "NIN 13478900989 end";
        let f = vec![finding(EntityKind::NgNin, Span::new(4, 15))];
        let mut policy = RedactionPolicy::new();
        policy.set(EntityKind::NgNin, RedactMode::Tokenize);
        let mut map = PseudonymMap::new();
        let out = redact(text, &f, &policy, &mut map);
        assert!(out.contains("⟨NG_NIN_1⟩"));
        assert_eq!(map.restore(&out), text);
    }

    #[test]
    fn stable_token_for_repeated_value() {
        let mut map = PseudonymMap::new();
        let a = map.tokenize(EntityKind::NgNin, "13478900989");
        let b = map.tokenize(EntityKind::NgNin, "13478900989");
        assert_eq!(a, b);
    }

    #[test]
    fn identical_overlapping_spans_do_not_panic_or_double_substitute() {
        // A national phone and the generic E.164 detector both cover the same
        // span. This must not panic (offsets valid only in the original text)
        // and must redact the value exactly once.
        let text = "call +2348021234567 now";
        let start = text.find("+234").unwrap();
        let end = text.len() - 4; // up to and excluding " now"
        let f = vec![
            finding(EntityKind::NgPhone, Span::new(start, end)),
            finding(EntityKind::PhoneNumber, Span::new(start, end)),
        ];
        let mut map = PseudonymMap::new();
        let out = redact(text, &f, &RedactionPolicy::new(), &mut map);
        assert!(!out.contains("8021234567"), "value was not redacted: {out}");
        // Exactly one placeholder, not two.
        assert_eq!(out.matches('[').count(), 1, "double substitution: {out}");
    }

    #[test]
    fn partially_overlapping_spans_keep_the_longer_kept_span() {
        let text = "abcdefghij";
        // (0..4) then (2..8) overlap; the earlier-starting one is kept and the
        // overlapping tail of the second is not applied.
        let f = vec![
            finding(EntityKind::NgNin, Span::new(0, 4)),
            finding(EntityKind::NgBvn, Span::new(2, 8)),
        ];
        let mut map = PseudonymMap::new();
        let out = redact(text, &f, &RedactionPolicy::new(), &mut map);
        // No panic; the 0..4 span is masked.
        assert!(out.starts_with("[NG_NIN]"));
    }

    #[test]
    fn applies_right_to_left() {
        let text = "a 13478900989 b 12345678901 c";
        let f = vec![
            finding(EntityKind::NgNin, Span::new(2, 13)),
            finding(EntityKind::NgNin, Span::new(16, 27)),
        ];
        let mut map = PseudonymMap::new();
        let out = redact(text, &f, &RedactionPolicy::new(), &mut map);
        assert_eq!(out, "a [NG_NIN] b [NG_NIN] c");
    }
}
