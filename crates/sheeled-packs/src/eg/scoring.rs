//! Scoring policy for the Egypt pack.

use sheeled_core::{EntityKind, EntityRule, ScoringPolicy};

pub fn policy() -> ScoringPolicy {
    ScoringPolicy::new(vec![
        // The 14-digit national ID has a distinctive, structurally validatable
        // format (century + date + governorate), so structure alone is enough,
        // though the check digit's algorithm is unpublished.
        EntityRule::unconfirmed_distinctive(EntityKind::EgNationalId),
        EntityRule::format_sufficient(EntityKind::EgPhone),
        // Meeza has one confirmed BIN range; a Luhn-valid card in that range
        // fires, but the entity is capped at Medium as more ranges are unknown.
        EntityRule::unconfirmed_distinctive(EntityKind::EgMeezaCard),
        EntityRule::checksummed(EntityKind::PaymentCard),
    ])
}
