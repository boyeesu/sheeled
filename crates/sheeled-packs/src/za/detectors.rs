//! Detector wiring for the South Africa pack.

use super::patterns::*;
use regex::Regex;
use sheeled_checksum::luhn_valid;
use sheeled_core::{Candidate, ChecksumAlgo, Detector, EntityKind, Evidence, Span};
use sheeled_detect::{RegexDetector, RegexRule};

pub fn build() -> Vec<Box<dyn Detector>> {
    let rules = vec![
        RegexRule::new(EntityKind::SaTaxRef, "za_tax_ref", ZA_TAX_REF),
        RegexRule::new(EntityKind::SaPassport, "za_passport", ZA_PASSPORT),
        RegexRule::new(EntityKind::SaPhone, "za_phone_e164", ZA_PHONE_E164),
        RegexRule::new(EntityKind::SaPhone, "za_phone_national", ZA_PHONE_NATIONAL),
    ];

    vec![
        Box::new(SaIdDetector::new()),
        Box::new(RegexDetector::new("za_regex", rules)),
    ]
}

/// A dedicated detector for the South African ID number.
///
/// The 13-digit number carries a Luhn check digit, so a valid checksum plus a
/// plausible date of birth is enough to fire without any context anchor. An
/// invalid checksum is a hard negative.
pub struct SaIdDetector {
    pattern: Regex,
}

impl Default for SaIdDetector {
    fn default() -> Self {
        Self::new()
    }
}

impl SaIdDetector {
    pub fn new() -> Self {
        Self {
            pattern: Regex::new(ZA_ID_NUMBER).expect("valid regex"),
        }
    }
}

impl Detector for SaIdDetector {
    fn name(&self) -> &'static str {
        "za_id"
    }

    fn entities(&self) -> &[EntityKind] {
        const E: &[EntityKind] = &[EntityKind::SaIdNumber];
        E
    }

    fn scan(&self, input: &str) -> Vec<Candidate> {
        let mut out = Vec::new();
        for m in self.pattern.find_iter(input) {
            let raw = m.as_str();
            let span = Span::new(m.start(), m.end());
            let mut cand = Candidate::new(EntityKind::SaIdNumber, span, raw).with_evidence(
                Evidence::FormatMatch {
                    pattern_id: "za_id_number".to_string(),
                },
            );

            if luhn_valid(raw) {
                cand = cand.with_evidence(Evidence::ChecksumValid {
                    algo: ChecksumAlgo::Luhn,
                });
            } else {
                cand = cand.with_evidence(Evidence::ChecksumInvalid {
                    algo: ChecksumAlgo::Luhn,
                });
            }
            out.push(cand);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fires_on_valid_luhn_id() {
        let d = SaIdDetector::new();
        let out = d.scan("ID 9807055009087 here");
        assert_eq!(out.len(), 1);
        assert!(out[0].has_checksum_valid());
    }

    #[test]
    fn rejects_bad_luhn() {
        let d = SaIdDetector::new();
        let out = d.scan("ID 9807055009080 here");
        assert!(out[0].has_hard_negative());
    }
}
