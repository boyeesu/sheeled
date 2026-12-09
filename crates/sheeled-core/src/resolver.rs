use crate::detector::Candidate;
use crate::entity::EntityKind;
use crate::finding::{EvidenceSummary, Finding};
use crate::jurisdiction::Jurisdiction;
use crate::pack::Uncertainty;
use serde::{Deserialize, Serialize};

/// How certain Sheeled is about a finding.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Confidence {
    Low,
    Medium,
    High,
}

/// What evidence an entity's format requires before it may fire.
///
/// The research is blunt about why this exists: only a few identifier families
/// in the target countries carry a checksum strong enough to stand alone — the
/// South African ID (Luhn over the whole number plus an embedded, validated
/// date) and payment cards (a BIN prefix **and** Luhn). Everything else,
/// including the CBN NUBAN, is a bare digit string that collides with amounts,
/// dates and phone numbers. Such entities must require a context anchor or be
/// suppressed.
///
/// NUBAN is the instructive case. It *has* a published check digit, but the
/// digit is computed over a bank code that is **not** part of the account
/// number, so validation has to guess it. Retrying a bank-code list makes an
/// arbitrary 10-digit number pass for whichever code fits (≈60% with the ten
/// codes Sheeled ships), so the checksum can only *support* a NUBAN, never
/// prove one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Requirement {
    /// The format alone is enough (a distinctive shape such as an E.164 phone).
    Format,
    /// The format is distinctive and the check character (if any) exists but
    /// its algorithm is unpublished, so confidence is capped below High.
    FormatUnconfirmed,
    /// A published, trusted checksum must validate before the entity fires.
    Checksum,
    /// A *contextual* anchor is required, because the bare format is too
    /// collision-prone to trust. Context means a keyword in the text, an NER tag
    /// or a dictionary hit — **not** a checksum. A valid checksum raises the
    /// confidence of an already-anchored candidate but cannot satisfy this
    /// requirement on its own (see [`Requirement::Checksum`] for the trusted
    /// case).
    Anchor,
    /// Like [`Requirement::Anchor`], but the format is also unconfirmed, so
    /// confidence is capped below High.
    AnchorUnconfirmed,
}

/// Per-entity scoring configuration.
#[derive(Clone, Debug)]
pub struct EntityRule {
    pub entity: EntityKind,
    pub requirement: Requirement,
    /// The highest confidence this entity may ever reach.
    pub confidence_ceiling: Confidence,
}

impl EntityRule {
    /// An entity with a reliable, published checksum **and** no free parameter
    /// the checker has to guess (South African ID, payment cards).
    pub fn checksummed(entity: EntityKind) -> Self {
        Self {
            entity,
            requirement: Requirement::Checksum,
            confidence_ceiling: Confidence::High,
        }
    }

    /// A bare-digit entity that needs a context anchor (NIN, BVN, Kenyan ID).
    pub fn anchored(entity: EntityKind) -> Self {
        Self {
            entity,
            requirement: Requirement::Anchor,
            confidence_ceiling: Confidence::High,
        }
    }

    /// An entity whose format alone is distinctive enough to fire (E.164 phone).
    pub fn format_sufficient(entity: EntityKind) -> Self {
        Self {
            entity,
            requirement: Requirement::Format,
            confidence_ceiling: Confidence::High,
        }
    }

    /// An entity whose format is documented but unconfirmed and is not
    /// distinctive enough to stand alone (AfriGo).
    pub fn unconfirmed(entity: EntityKind) -> Self {
        Self {
            entity,
            requirement: Requirement::AnchorUnconfirmed,
            confidence_ceiling: Confidence::Medium,
        }
    }

    /// An entity whose format is distinctive, but whose check character (if
    /// any) is not confirmed (Ghana Card, Egyptian national ID).
    pub fn unconfirmed_distinctive(entity: EntityKind) -> Self {
        Self {
            entity,
            requirement: Requirement::FormatUnconfirmed,
            confidence_ceiling: Confidence::Medium,
        }
    }
}

#[derive(Clone, Debug)]
pub struct ScoringPolicy {
    pub rules: Vec<EntityRule>,
}

impl ScoringPolicy {
    pub fn new(rules: Vec<EntityRule>) -> Self {
        Self { rules }
    }

    pub fn rule_for(&self, entity: EntityKind) -> Option<&EntityRule> {
        self.rules.iter().find(|r| r.entity == entity)
    }
}

/// Turns candidates into findings, applying checksum, anchor and structural rules.
pub struct Resolver {
    policy: ScoringPolicy,
    /// Jurisdiction to attribute findings to when the pack implies one.
    default_jurisdiction: Jurisdiction,
    uncertainties: Vec<Uncertainty>,
    /// Minimum NER confidence for a tag to count as support for an anchored
    /// entity whose keyword is missing.
    ///
    /// This is the precision/recall dial for an ML backend: a higher value
    /// admits fewer model-only findings (better precision), a lower one admits
    /// more (better recall). It exists so a deployment can tune the tradeoff
    /// against its own data rather than inheriting a hardcoded number.
    ner_threshold: f32,
}

/// The default NER support threshold.
///
/// Chosen because a token-classification softmax is well-calibrated enough that
/// a confidently-tagged entity is usually right, while anything softer is
/// usually a shape match. It is a starting point, not a law: measure it.
pub const DEFAULT_NER_THRESHOLD: f32 = 0.85;

impl Resolver {
    pub fn new(policy: ScoringPolicy, default_jurisdiction: Jurisdiction) -> Self {
        Self {
            policy,
            default_jurisdiction,
            uncertainties: Vec::new(),
            ner_threshold: DEFAULT_NER_THRESHOLD,
        }
    }

    pub fn with_uncertainties(mut self, u: Vec<Uncertainty>) -> Self {
        self.uncertainties = u;
        self
    }

    /// Set the minimum NER confidence that counts as support.
    pub fn with_ner_threshold(mut self, threshold: f32) -> Self {
        self.ner_threshold = threshold;
        self
    }

    pub fn resolve(&self, _input: &str, cands: Vec<Candidate>) -> Vec<Finding> {
        cands
            .into_iter()
            .filter_map(|c| self.resolve_one(c))
            .collect()
    }

    fn resolve_one(&self, c: Candidate) -> Option<Finding> {
        let rule = self.policy.rule_for(c.entity);

        // An impossible structure (a date of birth that cannot exist) is
        // definitive regardless of whether the check-digit algorithm is known.
        if c.has_structural_negative() {
            return None;
        }

        // A failed checksum kills the candidate outright, unless the entity's
        // check character is itself unconfirmed, in which case we cannot be
        // sure the algorithm we applied is the right one.
        if c.has_hard_negative() {
            let unconfirmed = rule
                .map(|r| {
                    matches!(
                        r.requirement,
                        Requirement::FormatUnconfirmed | Requirement::AnchorUnconfirmed
                    )
                })
                .unwrap_or(false);
            if !unconfirmed {
                return None;
            }
        }

        let confidence = self.score(&c, rule)?;
        let sensitivity = c.entity.default_sensitivity();

        let uncertainty = if rule
            .map(|r| {
                matches!(
                    r.requirement,
                    Requirement::FormatUnconfirmed | Requirement::AnchorUnconfirmed
                )
            })
            .unwrap_or(false)
        {
            self.uncertainties
                .iter()
                .find(|u| u.entity == c.entity)
                .cloned()
        } else {
            None
        };

        let rationale = c.evidence.iter().map(summarise).collect::<Vec<_>>();

        Some(Finding {
            entity: c.entity,
            span: c.span,
            confidence,
            jurisdiction: self.default_jurisdiction,
            sensitivity,
            rationale,
            uncertainty,
        })
    }

    fn score(&self, c: &Candidate, rule: Option<&EntityRule>) -> Option<Confidence> {
        // No rule means the entity is not part of this policy; skip it.
        let rule = rule?;

        let checksum_ok = c.has_checksum_valid();
        let ner_strong = c.best_ner_score().is_some_and(|s| s >= self.ner_threshold);
        let has_anchor = c.anchor_distance().is_some();
        // *Contextual* support: evidence drawn from the text around the span —
        // a keyword, an NER tag, a dictionary hit. A checksum is deliberately
        // excluded here: it is intrinsic to the value and can be weak (a NUBAN's
        // check digit is computed over a bank code the checker must guess), so
        // it may raise an anchored entity's confidence but must not, on its own,
        // satisfy an *anchor* requirement. A checksum that is genuinely trusted
        // is modelled by `Requirement::Checksum` instead.
        let contextual = has_anchor || ner_strong || c.has_dictionary_hit();

        // First, decide whether this candidate may fire at all.
        let confidence = match rule.requirement {
            // Bare formats that collide with ordinary numbers: require context.
            Requirement::Anchor | Requirement::AnchorUnconfirmed => {
                if !contextual {
                    return None;
                }
                if checksum_ok {
                    Confidence::High
                } else {
                    Confidence::Medium
                }
            }
            // A trusted checksum must validate.
            Requirement::Checksum => {
                if !checksum_ok {
                    return None;
                }
                Confidence::High
            }
            // The format alone is enough.
            Requirement::Format => Confidence::High,
            // The format is distinctive but the check is unconfirmed.
            Requirement::FormatUnconfirmed => {
                if has_anchor || checksum_ok {
                    Confidence::High
                } else {
                    Confidence::Medium
                }
            }
        };

        // Apply the ceiling.
        let capped = confidence.min(rule.confidence_ceiling);

        // Never emit a Low finding: it is noise by construction.
        if capped == Confidence::Low {
            None
        } else {
            Some(capped)
        }
    }
}

fn summarise(e: &crate::detector::Evidence) -> EvidenceSummary {
    use crate::detector::Evidence::*;
    match e {
        FormatMatch { pattern_id } => EvidenceSummary {
            kind: "format".into(),
            detail: pattern_id.clone(),
        },
        ChecksumValid { algo } => EvidenceSummary {
            kind: "checksum_valid".into(),
            detail: algo.label().into(),
        },
        ChecksumInvalid { algo } => EvidenceSummary {
            kind: "checksum_invalid".into(),
            detail: algo.label().into(),
        },
        StructuralValid { field } => EvidenceSummary {
            kind: "structural_valid".into(),
            detail: field.clone(),
        },
        StructuralInvalid { field } => EvidenceSummary {
            kind: "structural_invalid".into(),
            detail: field.clone(),
        },
        ContextKeyword {
            keyword,
            distance_tokens,
        } => EvidenceSummary {
            kind: "context".into(),
            detail: format!("{keyword} (+{distance_tokens} tokens)"),
        },
        NerScore { model, score } => EvidenceSummary {
            kind: "ner".into(),
            detail: format!("{model} {score:.2}"),
        },
        DictionaryHit { source, term } => EvidenceSummary {
            kind: "dictionary".into(),
            detail: format!("{source}:{term}"),
        },
        BinMatch { scheme } => EvidenceSummary {
            kind: "bin".into(),
            detail: scheme.clone(),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::detector::{ChecksumAlgo, Evidence};
    use crate::span::Span;

    fn policy() -> ScoringPolicy {
        ScoringPolicy::new(vec![
            EntityRule::anchored(EntityKind::NgNin),
            EntityRule::anchored(EntityKind::NgNuban),
            EntityRule::checksummed(EntityKind::SaIdNumber),
        ])
    }

    #[test]
    fn bare_nin_without_anchor_is_suppressed() {
        let r = Resolver::new(policy(), Jurisdiction::NG);
        let c = Candidate::new(EntityKind::NgNin, Span::new(0, 11), "13478900989").with_evidence(
            Evidence::FormatMatch {
                pattern_id: "ng_nin".into(),
            },
        );
        assert!(r.resolve("13478900989", vec![c]).is_empty());
    }

    #[test]
    fn nin_with_anchor_is_medium() {
        let r = Resolver::new(policy(), Jurisdiction::NG);
        let c = Candidate::new(EntityKind::NgNin, Span::new(0, 11), "13478900989")
            .with_evidence(Evidence::FormatMatch {
                pattern_id: "ng_nin".into(),
            })
            .with_evidence(Evidence::ContextKeyword {
                keyword: "NIN".into(),
                distance_tokens: 1,
            });
        let out = r.resolve("NIN 13478900989", vec![c]);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].confidence, Confidence::Medium);
    }

    #[test]
    fn anchored_entity_needs_context_a_checksum_will_not_do() {
        // A NUBAN candidate only exists when its checksum passed, but the
        // checksum is weak (the bank code is guessed), so on its own it must not
        // let the candidate fire. This was the false positive that flagged ~60%
        // of arbitrary 10-digit strings as bank accounts.
        let r = Resolver::new(policy(), Jurisdiction::NG);
        let c = Candidate::new(EntityKind::NgNuban, Span::new(0, 10), "1000000000")
            .with_evidence(Evidence::FormatMatch {
                pattern_id: "ng_nuban".into(),
            })
            .with_evidence(Evidence::ChecksumValid {
                algo: ChecksumAlgo::NubanMod10,
            });
        assert!(r.resolve("1000000000", vec![c]).is_empty());
    }

    #[test]
    fn anchored_entity_with_context_and_checksum_is_high() {
        let r = Resolver::new(policy(), Jurisdiction::NG);
        let c = Candidate::new(EntityKind::NgNuban, Span::new(0, 10), "0123456785")
            .with_evidence(Evidence::FormatMatch {
                pattern_id: "ng_nuban".into(),
            })
            .with_evidence(Evidence::ChecksumValid {
                algo: ChecksumAlgo::NubanMod10,
            })
            .with_evidence(Evidence::ContextKeyword {
                keyword: "account".into(),
                distance_tokens: 1,
            });
        let out = r.resolve("account 0123456785", vec![c]);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].confidence, Confidence::High);
    }

    #[test]
    fn valid_checksum_alone_is_high() {
        let r = Resolver::new(policy(), Jurisdiction::NG);
        let c = Candidate::new(EntityKind::SaIdNumber, Span::new(0, 13), "9807055009087")
            .with_evidence(Evidence::FormatMatch {
                pattern_id: "sa_id".into(),
            })
            .with_evidence(Evidence::ChecksumValid {
                algo: ChecksumAlgo::Luhn,
            });
        let out = r.resolve("9807055009087", vec![c]);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].confidence, Confidence::High);
    }

    #[test]
    fn failed_checksum_is_dropped() {
        let r = Resolver::new(policy(), Jurisdiction::NG);
        let c = Candidate::new(EntityKind::SaIdNumber, Span::new(0, 13), "9807055009088")
            .with_evidence(Evidence::ChecksumInvalid {
                algo: ChecksumAlgo::Luhn,
            });
        assert!(r.resolve("9807055009088", vec![c]).is_empty());
    }
}
