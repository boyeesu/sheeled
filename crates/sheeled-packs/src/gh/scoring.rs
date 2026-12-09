//! Scoring policy for the Ghana pack.

use sheeled_core::{EntityKind, EntityRule, ScoringPolicy};

pub fn policy() -> ScoringPolicy {
    ScoringPolicy::new(vec![
        // The Ghana Card PIN's format is distinctive (`GHA-` prefix) but its
        // check character is unconfirmed, so it is capped at Medium.
        EntityRule::unconfirmed_distinctive(EntityKind::GhCardPin),
        // The GRA TIN is less distinctive and its check character is also
        // unconfirmed.
        EntityRule::unconfirmed(EntityKind::GhGraTin),
        EntityRule::format_sufficient(EntityKind::GhPhone),
    ])
}
