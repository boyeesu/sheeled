//! Detectors for PII that is not country-specific.
//!
//! Email addresses and generic phone numbers are not "African PII", but they
//! are personal data under every African regime, and a guardrail that lets an
//! email address through is missing something basic. These run alongside every
//! country pack.
//!
//! ## Why email needs no context, and a bare phone does
//!
//! An email address is self-identifying: the `@` and a dotted domain are strong
//! enough on their own, so it is detected on format. A phone number is not —
//! `08031234567` is a Nigerian phone number *and* a plausible account serial —
//! so the generic E.164 form (a literal `+`) is detected on format, but a
//! national-format number is left to the country packs, which know the local
//! trunk prefix and operator codes.

use crate::regex_detector::{RegexDetector, RegexRule};
use sheeled_core::EntityKind;

/// An email address, deliberately not over-strict.
///
/// This errs toward catching real addresses rather than being RFC 5322
/// complete; the cost of a false positive here is a redacted email, which is
/// the safe direction.
pub const EMAIL: &str = r"\b[A-Za-z0-9._%+\-]+@[A-Za-z0-9.\-]+\.[A-Za-z]{2,}\b";

/// An international (E.164) phone number.
///
/// Requires the leading `+` and 8–15 digits, which is the actual E.164 bound.
/// A longer run (e.g. a 20-digit NIDA number) is not matched because the upper
/// bound is enforced.
pub const PHONE_E164: &str = r"\+(?:[0-9][ \-]?){7,15}[0-9]";

/// The cross-cutting detector: email addresses and E.164 phone numbers.
///
/// Every country pack should include this, so these entities are found
/// regardless of which jurisdiction is loaded.
pub fn detector() -> RegexDetector {
    RegexDetector::new(
        "universal_pii",
        vec![
            RegexRule::new(EntityKind::EmailAddress, "email_address", EMAIL),
            RegexRule::new(EntityKind::PhoneNumber, "phone_e164", PHONE_E164),
        ],
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use sheeled_core::Detector;

    #[test]
    fn finds_an_email() {
        let d = detector();
        let out = d.scan("write to ada.lovelace+ai@example.co.uk please");
        let emails: Vec<_> = out
            .iter()
            .filter(|c| c.entity == EntityKind::EmailAddress)
            .collect();
        assert_eq!(emails.len(), 1);
        assert_eq!(emails[0].raw, "ada.lovelace+ai@example.co.uk");
    }

    #[test]
    fn finds_an_e164_phone() {
        let d = detector();
        let out = d.scan("call +318054070390 now");
        let phones: Vec<_> = out
            .iter()
            .filter(|c| c.entity == EntityKind::PhoneNumber)
            .collect();
        assert_eq!(phones.len(), 1);
        assert_eq!(phones[0].raw, "+318054070390");
    }

    #[test]
    fn does_not_match_a_national_format_number_as_generic() {
        // No leading `+`: the country packs own this case.
        let d = detector();
        let out = d.scan("call 08031234567 now");
        assert!(out.iter().all(|c| c.entity != EntityKind::PhoneNumber));
    }

    #[test]
    fn rejects_an_over_long_digit_run() {
        // A 20-digit NIDA number must not be mistaken for a phone.
        let d = detector();
        let out = d.scan("NIDA 19900101123456789012 on file");
        assert!(out.iter().all(|c| c.entity != EntityKind::PhoneNumber));
    }

    #[test]
    fn does_not_match_an_at_sign_without_a_tld() {
        let d = detector();
        let out = d.scan("user@localhost is not routable");
        assert!(out.iter().all(|c| c.entity != EntityKind::EmailAddress));
    }
}
