//! Scoring policy for the Kenya pack.

use sheeled_core::{EntityKind, EntityRule, ScoringPolicy};

pub fn policy() -> ScoringPolicy {
    ScoringPolicy::new(vec![
        // No published checksums anywhere in this pack, so everything that is
        // a bare or near-bare digit string requires an anchor.
        EntityRule::anchored(EntityKind::KeNationalId),
        EntityRule::anchored(EntityKind::KeKraPin),
        EntityRule::anchored(EntityKind::KeMpesaPaybill),
        EntityRule::anchored(EntityKind::KeMpesaTill),
        // Phones are distinctive by shape.
        EntityRule::format_sufficient(EntityKind::KePhone),
    ])
}
