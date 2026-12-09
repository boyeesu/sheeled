//! Access to the *real* anchor keywords and scoring requirements from the
//! country packs.
//!
//! The generator must not invent its own idea of what makes an entity fire.
//! These helpers read the same `CountryPack::anchors` and
//! `CountryPack::scoring` the engine uses, so a generated sentence places a
//! value next to a keyword the engine actually recognises.

use sheeled_core::{EntityKind, Requirement, ScoringPolicy};

/// The anchor keywords declared for `entity` across all packs, lower-cased.
///
/// More than one keyword may be returned; the generator picks one.
pub fn keywords_for(entity: EntityKind) -> Vec<String> {
    let mut out = Vec::new();
    for pack in sheeled_packs::all_packs() {
        for (e, words) in pack.anchors() {
            if e == entity {
                out.extend(words.iter().map(|w| w.to_string()));
            }
        }
    }
    out.sort();
    out.dedup();
    out
}

/// The scoring requirement for `entity`, taken from the pack that owns it.
///
/// Returns `None` for an entity no pack scores (the cross-cutting ones, which
/// the engine scores itself).
pub fn requirement_for(entity: EntityKind) -> Option<Requirement> {
    for pack in sheeled_packs::all_packs() {
        let _ = &pack; // pack is used below via scoring()
        if let Some(rule) = pack.scoring().rule_for(entity) {
            return Some(rule.requirement);
        }
    }
    // Cross-cutting entities are scored by the engine, not a pack.
    match entity {
        EntityKind::EmailAddress | EntityKind::PhoneNumber | EntityKind::Address => {
            Some(Requirement::Format)
        }
        // A name has no keyword a pack can list; it needs support from the
        // gazetteer or a model before it fires.
        EntityKind::Person => Some(Requirement::Anchor),
        _ => None,
    }
}

/// Whether an entity can be expected to fire from a bare value with an anchor
/// keyword beside it (the common case the corpus tests).
pub fn is_anchorable(entity: EntityKind) -> bool {
    !keywords_for(entity).is_empty()
}

/// The union of all packs' scoring rules, for inspection in tests.
pub fn all_scoring_policies() -> Vec<ScoringPolicy> {
    sheeled_packs::all_packs()
        .iter()
        .map(|p| p.scoring())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nin_has_expected_keywords() {
        let k = keywords_for(EntityKind::NgNin);
        assert!(k.iter().any(|w| w == "NIN"), "got {k:?}");
    }

    #[test]
    fn nuban_is_anchored() {
        // NUBAN's checksum has an unknown free parameter (the bank code), so it
        // is anchored like NIN/BVN, not checksum-authoritative.
        assert_eq!(
            requirement_for(EntityKind::NgNuban),
            Some(Requirement::Anchor)
        );
    }

    #[test]
    fn nin_is_anchored() {
        assert_eq!(
            requirement_for(EntityKind::NgNin),
            Some(Requirement::Anchor)
        );
    }

    #[test]
    fn cross_cutting_entities_are_format_scored() {
        assert_eq!(
            requirement_for(EntityKind::EmailAddress),
            Some(Requirement::Format)
        );
        assert_eq!(
            requirement_for(EntityKind::PhoneNumber),
            Some(Requirement::Format)
        );
    }

    #[test]
    fn kenyan_phone_is_anchorable_or_format_sufficient() {
        // Phone numbers fire on format; no anchor is required.
        assert_eq!(
            requirement_for(EntityKind::KePhone),
            Some(Requirement::Format)
        );
    }
}
