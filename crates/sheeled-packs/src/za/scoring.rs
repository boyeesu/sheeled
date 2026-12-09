//! Scoring policy for the South Africa pack.

use sheeled_core::{EntityKind, EntityRule, ScoringPolicy};

pub fn policy() -> ScoringPolicy {
    ScoringPolicy::new(vec![
        // The ID number has a Luhn check digit, so a valid checksum is
        // authoritative and no anchor is needed.
        EntityRule::checksummed(EntityKind::SaIdNumber),
        // The SARS tax reference has no published checksum.
        EntityRule::anchored(EntityKind::SaTaxRef),
        // Passport numbers have no fixed published pattern.
        EntityRule::anchored(EntityKind::SaPassport),
        EntityRule::format_sufficient(EntityKind::SaPhone),
    ])
}
