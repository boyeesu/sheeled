use crate::entity::EntityKind;
use crate::span::Span;
use serde::{Deserialize, Serialize};

/// A candidate match produced by a single detector.
///
/// A candidate is deliberately *untrusted*. It carries the evidence that
/// supports it, and the `Resolver` decides whether the evidence is sufficient
/// to become a `Finding`.
#[derive(Clone, Debug)]
pub struct Candidate {
    pub entity: EntityKind,
    pub span: Span,
    pub raw: String,
    pub evidence: Vec<Evidence>,
}

impl Candidate {
    pub fn new(entity: EntityKind, span: Span, raw: impl Into<String>) -> Self {
        Self {
            entity,
            span,
            raw: raw.into(),
            evidence: Vec::new(),
        }
    }

    pub fn with_evidence(mut self, ev: Evidence) -> Self {
        self.evidence.push(ev);
        self
    }

    /// True if any evidence is a hard negative (an invalid checksum).
    pub fn has_hard_negative(&self) -> bool {
        self.evidence.iter().any(|e| {
            matches!(
                e,
                Evidence::ChecksumInvalid { .. } | Evidence::StructuralInvalid { .. }
            )
        })
    }

    /// True if the *structure* of the value is impossible (an invalid date of
    /// birth, a bad governorate). Unlike a checksum, this is definitive even
    /// when the checksum algorithm is unknown.
    pub fn has_structural_negative(&self) -> bool {
        self.evidence
            .iter()
            .any(|e| matches!(e, Evidence::StructuralInvalid { .. }))
    }

    pub fn has_checksum_valid(&self) -> bool {
        self.evidence
            .iter()
            .any(|e| matches!(e, Evidence::ChecksumValid { .. }))
    }

    pub fn anchor_distance(&self) -> Option<u16> {
        self.evidence
            .iter()
            .filter_map(|e| match e {
                Evidence::ContextKeyword {
                    distance_tokens, ..
                } => Some(*distance_tokens),
                _ => None,
            })
            .min()
    }

    pub fn best_ner_score(&self) -> Option<f32> {
        self.evidence
            .iter()
            .filter_map(|e| match e {
                Evidence::NerScore { score, .. } => Some(*score),
                _ => None,
            })
            .fold(None, |acc: Option<f32>, s| {
                Some(acc.map_or(s, |a| a.max(s)))
            })
    }

    /// True if a curated dictionary (gazetteer) matched the span.
    pub fn has_dictionary_hit(&self) -> bool {
        self.evidence
            .iter()
            .any(|e| matches!(e, Evidence::DictionaryHit { .. }))
    }
}

/// What supports (or refutes) a candidate.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[non_exhaustive]
pub enum Evidence {
    /// The text matched a pattern for this entity.
    FormatMatch { pattern_id: String },
    /// A published checksum algorithm accepted the value. Strong positive.
    ChecksumValid { algo: ChecksumAlgo },
    /// A published checksum algorithm rejected the value. Hard negative.
    ChecksumInvalid { algo: ChecksumAlgo },
    /// A structural field (a date of birth, a governorate code) was valid.
    StructuralValid { field: String },
    /// A structural field was invalid. Hard negative.
    StructuralInvalid { field: String },
    /// A context keyword appeared within `distance_tokens` tokens.
    ContextKeyword {
        keyword: String,
        distance_tokens: u16,
    },
    /// An NER model scored the span.
    NerScore { model: String, score: f32 },
    /// A curated dictionary (gazetteer) matched the span.
    ///
    /// This is deliberately distinct from [`Evidence::NerScore`]: a dictionary
    /// hit is a known term, not a model probability, so the model-confidence
    /// threshold does not govern it. Keeping them apart is what lets the two
    /// kinds of support be tuned independently.
    DictionaryHit { source: String, term: String },
    /// A card BIN matched a known scheme range.
    BinMatch { scheme: String },
}

/// Checksum algorithms Sheeled implements.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ChecksumAlgo {
    /// ISO/IEC 7812 Luhn. Used by payment cards and South African ID numbers.
    Luhn,
    /// Central Bank of Nigeria NUBAN check digit (weighted mod-10).
    NubanMod10,
    /// Generic weighted mod-11 with a configurable overflow character.
    WeightedMod11,
}

impl ChecksumAlgo {
    pub fn label(&self) -> &'static str {
        match self {
            ChecksumAlgo::Luhn => "luhn",
            ChecksumAlgo::NubanMod10 => "nuban_mod10",
            ChecksumAlgo::WeightedMod11 => "weighted_mod11",
        }
    }
}

/// A detector scans text and emits candidates for one or more entity kinds.
///
/// Detectors must never return a final decision; they return evidence.
pub trait Detector: Send + Sync {
    fn name(&self) -> &'static str;
    fn entities(&self) -> &[EntityKind];
    fn scan(&self, input: &str) -> Vec<Candidate>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hard_negative_detected() {
        let c = Candidate::new(EntityKind::NgNuban, Span::new(0, 10), "0123456789").with_evidence(
            Evidence::ChecksumInvalid {
                algo: ChecksumAlgo::NubanMod10,
            },
        );
        assert!(c.has_hard_negative());
    }

    #[test]
    fn anchor_distance_takes_minimum() {
        let c = Candidate::new(EntityKind::NgNin, Span::new(0, 11), "12345678901")
            .with_evidence(Evidence::ContextKeyword {
                keyword: "NIN".into(),
                distance_tokens: 8,
            })
            .with_evidence(Evidence::ContextKeyword {
                keyword: "identity".into(),
                distance_tokens: 2,
            });
        assert_eq!(c.anchor_distance(), Some(2));
    }
}
