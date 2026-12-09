//! Scoring policy for the Nigeria pack.
//!
//! The split here is the heart of the false-positive strategy:
//!
//! - Verve and generic cards carry a published checksum **and** a known BIN
//!   prefix range, so the checksum is authoritative and they need no anchor.
//!   The BIN is the real discriminator; Luhn alone would not be enough.
//! - NIN, BVN, TIN in all its formats, and **NUBAN** are bare-digit strings
//!   that collide with ordinary numbers. They are suppressed unless a context
//!   anchor or the NER model supports them.
//! - AfriGo has no published BIN range, so it is flagged as unconfirmed and
//!   capped at Medium confidence.
//!
//! ## Why NUBAN is anchored, not checksum-authoritative
//!
//! NUBAN's check digit is computed over the **3-digit CBN bank code
//! concatenated with the 9-digit serial**, but the bank code is *not* part of
//! the account number — so validation must guess it. The check digit is a
//! function of the bank code, so trying a bank-code list means an arbitrary
//! 10-digit number passes for whichever code happens to fit: with the ten codes
//! Sheeled ships, **≈60% of random 10-digit numbers validate** under some code.
//! A single code would still be 10%, the same as Luhn with no BIN — weak.
//! The checksum therefore *supports* a NUBAN (raising it to High) but cannot
//! *prove* one; only a context anchor can, exactly as for NIN and BVN.

use sheeled_core::{EntityKind, EntityRule, ScoringPolicy};

pub fn policy() -> ScoringPolicy {
    ScoringPolicy::new(vec![
        // NUBAN: anchored (its bank code is unknown, so the checksum is only
        // supporting evidence — see the module note above).
        EntityRule::anchored(EntityKind::NgNuban),
        // Cards: BIN prefix + Luhn, so the checksum is authoritative.
        EntityRule::checksummed(EntityKind::NgVerveCard),
        EntityRule::checksummed(EntityKind::PaymentCard), // BIN prefix + Luhn.
        EntityRule::anchored(EntityKind::NgNin),
        EntityRule::anchored(EntityKind::NgBvn),
        EntityRule::anchored(EntityKind::NgTinNrs),
        EntityRule::anchored(EntityKind::NgTinJtb),
        EntityRule::anchored(EntityKind::NgTaxId2026),
        // Phones are distinctive enough that their own format is the anchor.
        EntityRule::format_sufficient(EntityKind::NgPhone),
        // Unconfirmed: no published BIN range.
        EntityRule::unconfirmed(EntityKind::NgAfriGoCard),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;
    use sheeled_core::resolver::Requirement;

    #[test]
    fn nin_requires_anchor() {
        let p = policy();
        assert_eq!(
            p.rule_for(EntityKind::NgNin).unwrap().requirement,
            Requirement::Anchor
        );
    }

    #[test]
    fn nuban_requires_an_anchor() {
        // The bank code is not in the account number, so the NUBAN checksum is
        // only supporting evidence — a bare 10-digit string must not fire.
        let p = policy();
        let r = p.rule_for(EntityKind::NgNuban).unwrap();
        assert_eq!(r.requirement, Requirement::Anchor);
    }

    #[test]
    fn afrigo_is_unconfirmed() {
        let p = policy();
        assert_eq!(
            p.rule_for(EntityKind::NgAfriGoCard).unwrap().requirement,
            Requirement::AnchorUnconfirmed
        );
    }
}
