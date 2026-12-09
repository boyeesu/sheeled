//! The set of entities the generator knows how to synthesize.

use sheeled_core::EntityKind;

/// Every entity [`crate::generate::generate`] can produce.
///
/// This is deliberately the full set from `EntityKind` rather than a curated
/// subset: the generator is also a fuzzer, so it should be able to exercise
/// every detector, including the cross-cutting `PHONE_NUMBER`/`EMAIL_ADDRESS`
/// and the generic `PAYMENT_CARD`.
pub const GENERATED_ENTITIES: &[EntityKind] = &[
    // Nigeria
    EntityKind::NgNin,
    EntityKind::NgBvn,
    EntityKind::NgTinNrs,
    EntityKind::NgTinJtb,
    EntityKind::NgTaxId2026,
    EntityKind::NgNuban,
    EntityKind::NgPhone,
    EntityKind::NgVerveCard,
    EntityKind::NgAfriGoCard,
    // Kenya
    EntityKind::KeNationalId,
    EntityKind::KeKraPin,
    EntityKind::KePhone,
    EntityKind::KeMpesaPaybill,
    EntityKind::KeMpesaTill,
    // South Africa
    EntityKind::SaIdNumber,
    EntityKind::SaTaxRef,
    EntityKind::SaPhone,
    EntityKind::SaPassport,
    // Ghana
    EntityKind::GhCardPin,
    EntityKind::GhGraTin,
    EntityKind::GhPhone,
    // Egypt
    EntityKind::EgNationalId,
    EntityKind::EgPhone,
    EntityKind::EgMeezaCard,
    // Rwanda
    EntityKind::RwNationalId,
    EntityKind::RwPhone,
    // Morocco
    EntityKind::MaCin,
    EntityKind::MaPhone,
    // Senegal
    EntityKind::SnNin,
    EntityKind::SnPhone,
    // Ethiopia
    EntityKind::EtFayda,
    EntityKind::EtPhone,
    // Tanzania
    EntityKind::TzNida,
    EntityKind::TzPhone,
    // Uganda
    EntityKind::UgNin,
    EntityKind::UgPhone,
    // Cross-cutting
    EntityKind::PaymentCard,
    EntityKind::PhoneNumber,
    EntityKind::EmailAddress,
    // Cross-cutting unstructured personal data. Generated from curated African
    // name and street lists so the model sees African shapes, not only the
    // western names in the public PII corpora.
    EntityKind::Person,
    EntityKind::Address,
];

/// The ISO 3166-1 alpha-2 code of the country an entity belongs to, or an empty
/// string for cross-cutting entities.
pub fn country_of(entity: EntityKind) -> &'static str {
    use EntityKind::*;
    match entity {
        NgNin | NgBvn | NgTinNrs | NgTinJtb | NgTaxId2026 | NgNuban | NgPhone | NgVerveCard
        | NgAfriGoCard => "NG",
        KeNationalId | KeKraPin | KePhone | KeMpesaPaybill | KeMpesaTill => "KE",
        SaIdNumber | SaTaxRef | SaPhone | SaPassport => "ZA",
        GhCardPin | GhGraTin | GhPhone => "GH",
        EgNationalId | EgPhone | EgMeezaCard => "EG",
        RwNationalId | RwPhone => "RW",
        MaCin | MaPhone => "MA",
        SnNin | SnPhone => "SN",
        EtFayda | EtPhone => "ET",
        TzNida | TzPhone => "TZ",
        UgNin | UgPhone => "UG",
        PaymentCard | PhoneNumber | EmailAddress | Person | Address => "",
        // Non-exhaustive upstream: unknown entities have no country.
        _ => "",
    }
}

/// Entities that cannot be learned from a generated value, and why.
///
/// A model learns a mapping from text to label. If two entities produce
/// *identical text*, or an entity has no value pattern at all, no model can
/// separate them and including them only adds noise. These are excluded from
/// the training set; the rules engine handles them by context instead.
pub fn untrainable(entity: EntityKind) -> Option<&'static str> {
    use EntityKind::*;
    match entity {
        // No published BIN: an AfriGo card is detected by context, not by
        // value. Training on it would teach the model to guess AfriGo on
        // unrelated card numbers.
        NgAfriGoCard => Some("no published BIN; context-only"),
        _ => None,
    }
}

/// The entities a model can actually be trained to recognise.
///
/// [`GENERATED_ENTITIES`] minus anything [`untrainable`] rejects.
pub fn trainable_entities() -> Vec<EntityKind> {
    GENERATED_ENTITIES
        .iter()
        .copied()
        .filter(|e| untrainable(*e).is_none())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn no_duplicates() {
        let set: HashSet<_> = GENERATED_ENTITIES.iter().collect();
        assert_eq!(set.len(), GENERATED_ENTITIES.len());
    }

    #[test]
    fn covers_all_of_entity_kind() {
        // The list must not silently fall behind `EntityKind`. If a new variant
        // is added, this fails until the generator handles it.
        let all = sheeled_core::all_entity_kinds();
        for e in all {
            assert!(
                GENERATED_ENTITIES.contains(&e),
                "{e:?} is not covered by the generator"
            );
        }
    }
}
