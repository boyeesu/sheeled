use regex::Regex;
use sheeled_checksum::{luhn_valid, nuban_valid};
use sheeled_core::{Candidate, ChecksumAlgo, Detector, EntityKind, Evidence, Span};

/// A card scheme: a name, the entity it yields, and the BIN prefix ranges that
/// identify it.
///
/// A BIN prefix is required. ISO/IEC 7812 defines a card number as an
/// Issuer Identification Number followed by an account number and a Luhn check
/// digit; the IIN is what distinguishes a card from any other Luhn-valid digit
/// string (such as a South African ID number, which is also Luhn-valid). Firing
/// on Luhn alone produces exactly the false positive the design warns against.
pub struct CardScheme {
    pub name: &'static str,
    pub entity: EntityKind,
    /// Inclusive 6-digit BIN ranges, e.g. [(506099, 506198)].
    pub bin_ranges: &'static [(u32, u32)],
    /// Accepted lengths.
    pub lengths: &'static [usize],
}

/// Applies published checksums to digit runs found in text.
///
/// This detector deliberately over-collects: it finds plausible digit runs and
/// then attaches strong evidence (valid/invalid checksum), leaving the decision
/// to the resolver. A failed checksum is a hard negative.
pub struct ChecksumDetector {
    name: &'static str,
    entities: Vec<EntityKind>,
    digit_run: Regex,
    schemes: Vec<CardScheme>,
    /// Bank codes to attempt when validating a NUBAN. NUBAN's bank code is not
    /// embedded in the account number, so we try the configured set.
    nuban_bank_codes: Vec<String>,
}

impl ChecksumDetector {
    pub fn new(schemes: Vec<CardScheme>, nuban_bank_codes: Vec<String>) -> Self {
        let mut entities = vec![EntityKind::PaymentCard];
        // Declare the specific entity of every scheme this detector can match.
        // A scheme like Verve carries its own entity (`NG_VERVE_CARD`) and the
        // payment-card path emits it, so omitting it here made the detector
        // under-report what it produces — `/packs` builds its list from these
        // declarations and so advertised less than the engine detects.
        entities.extend(schemes.iter().map(|s| s.entity));
        if !nuban_bank_codes.is_empty() {
            entities.push(EntityKind::NgNuban);
        }
        entities.sort_by_key(|e| e.label());
        entities.dedup();

        Self {
            name: "checksum",
            entities,
            // 10-19 digit runs (NUBAN is 10, cards up to 19), allowing the
            // common space/hyphen groupings.
            digit_run: Regex::new(r"\b(?:\d[ -]?){9,18}\d\b").expect("valid regex"),
            schemes,
            nuban_bank_codes,
        }
    }

    fn digits_only(s: &str) -> String {
        s.chars().filter(|c| c.is_ascii_digit()).collect()
    }
}

impl Detector for ChecksumDetector {
    fn name(&self) -> &'static str {
        self.name
    }

    fn entities(&self) -> &[EntityKind] {
        &self.entities
    }

    fn scan(&self, input: &str) -> Vec<Candidate> {
        let mut out = Vec::new();

        for m in self.digit_run.find_iter(input) {
            let span = Span::new(m.start(), m.end());
            let digits = Self::digits_only(m.as_str());

            // --- Payment card path (BIN prefix + Luhn) ---
            // A card must match a known scheme's BIN range *and* pass Luhn.
            // Luhn alone is not sufficient: a South African ID number is also
            // Luhn-valid, so firing on Luhn alone would misreport IDs as cards.
            if (12..=19).contains(&digits.len()) {
                if let Some(scheme) = self.match_scheme(&digits) {
                    let mut cand = Candidate::new(scheme.entity, span, m.as_str())
                        .with_evidence(Evidence::FormatMatch {
                            pattern_id: format!("card_{}", scheme.name),
                        })
                        .with_evidence(Evidence::BinMatch {
                            scheme: scheme.name.to_string(),
                        });
                    if luhn_valid(&digits) {
                        cand = cand.with_evidence(Evidence::ChecksumValid {
                            algo: ChecksumAlgo::Luhn,
                        });
                    } else {
                        cand = cand.with_evidence(Evidence::ChecksumInvalid {
                            algo: ChecksumAlgo::Luhn,
                        });
                    }
                    out.push(cand);
                    continue;
                }
            }

            // --- NUBAN path (10 digits + published mod-10) ---
            if digits.len() == 10 {
                for code in &self.nuban_bank_codes {
                    if nuban_valid(&digits, code) {
                        out.push(
                            Candidate::new(EntityKind::NgNuban, span, m.as_str())
                                .with_evidence(Evidence::FormatMatch {
                                    pattern_id: "ng_nuban".to_string(),
                                })
                                .with_evidence(Evidence::ChecksumValid {
                                    algo: ChecksumAlgo::NubanMod10,
                                }),
                        );
                        break;
                    }
                }
            }
        }

        out
    }
}

impl ChecksumDetector {
    fn match_scheme(&self, digits: &str) -> Option<&CardScheme> {
        let len = digits.len();
        // Extended to 8-digit BINs internally; the first 6 are enough for the
        // ranges Sheeled ships.
        let bin6: u32 = digits.get(..6)?.parse().ok()?;
        for scheme in &self.schemes {
            if !scheme.lengths.contains(&len) {
                continue;
            }
            for (lo, hi) in scheme.bin_ranges {
                if bin6 >= *lo && bin6 <= *hi {
                    return Some(scheme);
                }
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn detector() -> ChecksumDetector {
        ChecksumDetector::new(crate::schemes::all(), vec!["058".to_string()])
    }

    #[test]
    fn detects_nuban_with_valid_checksum() {
        let d = detector();
        let out = d.scan("account 0123456785 please");
        assert!(out
            .iter()
            .any(|c| c.entity == EntityKind::NgNuban && c.has_checksum_valid()));
    }

    #[test]
    fn rejects_nuban_with_bad_checksum() {
        let d = detector();
        // This has a wrong last digit and should not produce a NUBAN candidate.
        let out = d.scan("account 0123456789 please");
        assert!(!out.iter().any(|c| c.entity == EntityKind::NgNuban));
    }

    #[test]
    fn detects_luhn_valid_card() {
        let d = detector();
        let out = d.scan("pay with 4242424242424242 now");
        assert!(out.iter().any(|c| c.entity == EntityKind::PaymentCard));
    }

    #[test]
    fn detects_verve_card() {
        let d = detector();
        // A valid Luhn number in the Verve 506099-506198 range.
        let out = d.scan("charge 5060991234567895 today");
        assert!(out.iter().any(|c| c.entity == EntityKind::NgVerveCard));
    }

    #[test]
    fn luhn_valid_number_without_a_card_bin_is_not_a_card() {
        // 9807055009087 is a valid South African ID (Luhn passes) but its
        // leading digits are not any card BIN, so it must not be a card.
        let d = detector();
        let out = d.scan("ID 9807055009087 on file");
        assert!(
            !out.iter().any(|c| c.entity == EntityKind::PaymentCard
                || c.entity == EntityKind::NgVerveCard),
            "a Luhn-valid non-card number must not be reported as a card"
        );
    }

    #[test]
    fn card_bin_with_bad_luhn_is_a_hard_negative() {
        let d = detector();
        // Visa BIN, but the final digit is wrong.
        let out = d.scan("pay with 4242424242424241 now");
        let card = out.iter().find(|c| c.entity == EntityKind::PaymentCard);
        assert!(card.map(|c| c.has_hard_negative()).unwrap_or(false));
    }
}
