//! Detector wiring for the Egypt pack.

use super::patterns::*;
use regex::Regex;
use sheeled_core::{Candidate, Detector, EntityKind, Evidence, Span};
use sheeled_detect::checksum_detector::CardScheme;
use sheeled_detect::{ChecksumDetector, RegexDetector, RegexRule};

pub fn build() -> Vec<Box<dyn Detector>> {
    let rules = vec![
        RegexRule::new(EntityKind::EgPhone, "eg_phone_e164", EG_PHONE_E164),
        RegexRule::new(EntityKind::EgPhone, "eg_phone_national", EG_PHONE_NATIONAL),
    ];

    let schemes = vec![CardScheme {
        name: "meeza",
        entity: EntityKind::EgMeezaCard,
        bin_ranges: MEEZA_BINS,
        lengths: MEEZA_LENGTHS,
    }];

    // Meeza first (more specific), then the international schemes so that a
    // Visa or Mastercard presented in Egypt is still caught.
    let mut all_schemes = schemes;
    all_schemes.extend(sheeled_detect::international_schemes());

    vec![
        Box::new(EgIdDetector::new()),
        Box::new(RegexDetector::new("eg_regex", rules)),
        Box::new(ChecksumDetector::new(all_schemes, vec![])),
    ]
}

/// Detector for the Egyptian 14-digit national ID.
///
/// The ID is `C YYMMDD GG SSSS D`: a century digit, a date of birth, a
/// governorate code, a serial (whose last digit encodes sex) and an
/// unpublished check digit. Sheeled validates the century digit, the date and
/// the governorate, which is strong structural evidence even without the
/// checksum.
pub struct EgIdDetector {
    pattern: Regex,
}

impl Default for EgIdDetector {
    fn default() -> Self {
        Self::new()
    }
}

impl EgIdDetector {
    pub fn new() -> Self {
        Self {
            pattern: Regex::new(EG_NATIONAL_ID).expect("valid regex"),
        }
    }
}

impl Detector for EgIdDetector {
    fn name(&self) -> &'static str {
        "eg_id"
    }

    fn entities(&self) -> &[EntityKind] {
        const E: &[EntityKind] = &[EntityKind::EgNationalId];
        E
    }

    fn scan(&self, input: &str) -> Vec<Candidate> {
        let mut out = Vec::new();
        for m in self.pattern.find_iter(input) {
            let raw = m.as_str();
            let span = Span::new(m.start(), m.end());
            let mut cand = Candidate::new(EntityKind::EgNationalId, span, raw).with_evidence(
                Evidence::FormatMatch {
                    pattern_id: "eg_national_id".to_string(),
                },
            );
            if let Some((century, gov)) = parse_egyptian_id(raw) {
                cand = cand.with_evidence(Evidence::StructuralValid {
                    field: format!("century:{century},governorate:{gov}"),
                });
            } else {
                cand = cand.with_evidence(Evidence::StructuralInvalid {
                    field: "date".to_string(),
                });
            }
            out.push(cand);
        }
        out
    }
}

/// Returns `(century, governorate)` if the embedded date is plausible.
fn parse_egyptian_id(digits: &str) -> Option<(u8, u8)> {
    if digits.len() != 14 {
        return None;
    }
    let century: u8 = digits[0..1].parse().ok()?;
    if century != 2 && century != 3 {
        return None;
    }
    let month: u8 = digits[3..5].parse().ok()?;
    let day: u8 = digits[5..7].parse().ok()?;
    if !valid_mm_dd(month, day) {
        return None;
    }
    let governorate: u8 = digits[7..9].parse().ok()?;
    Some((century, governorate))
}

fn valid_mm_dd(month: u8, day: u8) -> bool {
    let max = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => 29,
        _ => return false,
    };
    (1..=max).contains(&day)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_a_valid_id() {
        // 2 | 82-04-27 | 03 | 3784 | 6
        assert_eq!(parse_egyptian_id("28204270337846"), Some((2, 3)));
    }

    #[test]
    fn rejects_impossible_date() {
        assert_eq!(parse_egyptian_id("28213270337846"), None);
    }
}
