use serde::{Deserialize, Serialize};

/// The kinds of entity Sheeled can detect.
///
/// Variants are namespaced by jurisdiction so that two countries with an
/// identically-shaped number (Nigeria NIN and BVN are both 11 digits) stay
/// distinct values.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[non_exhaustive]
pub enum EntityKind {
    // Nigeria
    NgNin,
    NgBvn,
    NgTinNrs,
    NgTinJtb,
    NgTaxId2026,
    NgNuban,
    NgPhone,
    NgVerveCard,
    NgAfriGoCard,

    // Kenya
    KeNationalId,
    KeKraPin,
    KePhone,
    KeMpesaPaybill,
    KeMpesaTill,

    // South Africa
    SaIdNumber,
    SaTaxRef,
    SaPhone,
    SaPassport,

    // Ghana
    GhCardPin,
    GhGraTin,
    GhPhone,

    // Egypt
    EgNationalId,
    EgPhone,
    EgMeezaCard,

    // Rwanda
    RwNationalId,
    RwPhone,

    // Morocco
    MaCin,
    MaPhone,

    // Senegal
    SnNin,
    SnPhone,

    // Ethiopia
    EtFayda,
    EtPhone,

    // Tanzania
    TzNida,
    TzPhone,

    // Uganda
    UgNin,
    UgPhone,

    // Cross-cutting (structured)
    PaymentCard,
    PhoneNumber,
    EmailAddress,

    // Cross-cutting (unstructured personal data)
    //
    // These are the entities a rules engine cannot enumerate: there is no finite
    // list of names or addresses. They are emitted as *candidates* by a
    // heuristic detector and normally require NER support before they fire, so a
    // build with no model does not guess at names.
    Person,
    Address,

    // Credentials and secrets
    //
    // Not personal data, but the other half of what leaks through an AI gateway:
    // an engineer pastes a config, a notebook, or a stack trace and a live
    // credential goes to a third-party model. Detected on format (a recognisable
    // prefix and shape), so they fire with no context and no model.
    ApiKey,
    CloudAccessKey,
    PrivateKey,
    ConnectionString,
    JsonWebToken,
    GenericSecret,
}

impl EntityKind {
    /// A stable machine-readable label, used in JSON output and policy input.
    pub fn label(&self) -> &'static str {
        match self {
            EntityKind::NgNin => "NG_NIN",
            EntityKind::NgBvn => "NG_BVN",
            EntityKind::NgTinNrs => "NG_TIN_NRS",
            EntityKind::NgTinJtb => "NG_TIN_JTB",
            EntityKind::NgTaxId2026 => "NG_TAX_ID_2026",
            EntityKind::NgNuban => "NG_NUBAN",
            EntityKind::NgPhone => "NG_PHONE",
            EntityKind::NgVerveCard => "NG_VERVE_CARD",
            EntityKind::NgAfriGoCard => "NG_AFRIGO_CARD",
            EntityKind::KeNationalId => "KE_NATIONAL_ID",
            EntityKind::KeKraPin => "KE_KRA_PIN",
            EntityKind::KePhone => "KE_PHONE",
            EntityKind::KeMpesaPaybill => "KE_MPESA_PAYBILL",
            EntityKind::KeMpesaTill => "KE_MPESA_TILL",
            EntityKind::SaIdNumber => "ZA_ID_NUMBER",
            EntityKind::SaTaxRef => "ZA_TAX_REF",
            EntityKind::SaPhone => "ZA_PHONE",
            EntityKind::SaPassport => "ZA_PASSPORT",
            EntityKind::GhCardPin => "GH_CARD_PIN",
            EntityKind::GhGraTin => "GH_GRA_TIN",
            EntityKind::GhPhone => "GH_PHONE",
            EntityKind::EgNationalId => "EG_NATIONAL_ID",
            EntityKind::EgPhone => "EG_PHONE",
            EntityKind::EgMeezaCard => "EG_MEEZA_CARD",
            EntityKind::RwNationalId => "RW_NATIONAL_ID",
            EntityKind::RwPhone => "RW_PHONE",
            EntityKind::MaCin => "MA_CIN",
            EntityKind::MaPhone => "MA_PHONE",
            EntityKind::SnNin => "SN_NIN",
            EntityKind::SnPhone => "SN_PHONE",
            EntityKind::EtFayda => "ET_FAYDA",
            EntityKind::EtPhone => "ET_PHONE",
            EntityKind::TzNida => "TZ_NIDA",
            EntityKind::TzPhone => "TZ_PHONE",
            EntityKind::UgNin => "UG_NIN",
            EntityKind::UgPhone => "UG_PHONE",
            EntityKind::PaymentCard => "PAYMENT_CARD",
            EntityKind::PhoneNumber => "PHONE_NUMBER",
            EntityKind::EmailAddress => "EMAIL_ADDRESS",
            EntityKind::Person => "PERSON",
            EntityKind::Address => "ADDRESS",
            EntityKind::ApiKey => "API_KEY",
            EntityKind::CloudAccessKey => "CLOUD_ACCESS_KEY",
            EntityKind::PrivateKey => "PRIVATE_KEY",
            EntityKind::ConnectionString => "CONNECTION_STRING",
            EntityKind::JsonWebToken => "JWT",
            EntityKind::GenericSecret => "SECRET",
        }
    }

    /// The default sensitivity classification for this entity.
    pub fn default_sensitivity(&self) -> Sensitivity {
        match self {
            EntityKind::NgNuban
            | EntityKind::NgVerveCard
            | EntityKind::NgAfriGoCard
            | EntityKind::EgMeezaCard
            | EntityKind::PaymentCard => Sensitivity::Financial,
            // Credentials: the leak that most directly enables an account
            // takeover, and never legitimately part of a prompt.
            EntityKind::ApiKey
            | EntityKind::CloudAccessKey
            | EntityKind::PrivateKey
            | EntityKind::ConnectionString
            | EntityKind::JsonWebToken
            | EntityKind::GenericSecret => Sensitivity::Credential,
            _ => Sensitivity::Personal,
        }
    }

    /// The entity whose [`label`](Self::label) is `label`, if any.
    ///
    /// The inverse of `label`, used to map a model's output labels back to
    /// entities. Matching is on the exact machine label (e.g. `"NG_NIN"`); a
    /// leading `B-`/`I-` BIO prefix is stripped first, so both `"NG_NIN"` and
    /// `"B-NG_NIN"` resolve.
    pub fn from_label(label: &str) -> Option<Self> {
        let base = label
            .strip_prefix("B-")
            .or_else(|| label.strip_prefix("I-"))
            .unwrap_or(label);
        all_entity_kinds().into_iter().find(|e| e.label() == base)
    }
}

/// Every [`EntityKind`] variant, in a stable order.
///
/// Kept as the single source of truth for "what entities exist", so coverage
/// checks (e.g. the dataset generator, documentation) cannot silently fall
/// behind when a variant is added. There is no `strum`/`EnumIter` dependency
/// here because this crate keeps its dependency surface deliberately small.
pub fn all_entity_kinds() -> Vec<EntityKind> {
    use EntityKind::*;
    vec![
        NgNin,
        NgBvn,
        NgTinNrs,
        NgTinJtb,
        NgTaxId2026,
        NgNuban,
        NgPhone,
        NgVerveCard,
        NgAfriGoCard,
        KeNationalId,
        KeKraPin,
        KePhone,
        KeMpesaPaybill,
        KeMpesaTill,
        SaIdNumber,
        SaTaxRef,
        SaPhone,
        SaPassport,
        GhCardPin,
        GhGraTin,
        GhPhone,
        EgNationalId,
        EgPhone,
        EgMeezaCard,
        RwNationalId,
        RwPhone,
        MaCin,
        MaPhone,
        SnNin,
        SnPhone,
        EtFayda,
        EtPhone,
        TzNida,
        TzPhone,
        UgNin,
        UgPhone,
        PaymentCard,
        PhoneNumber,
        EmailAddress,
        Person,
        Address,
    ]
}

/// How sensitive a detected entity is. Drives redaction defaults and which
/// legal obligations attach.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Sensitivity {
    /// Ordinary personal data.
    Personal,
    /// Special category under most African regimes (health, biometric, genetic,
    /// political, religious, children's data).
    SpecialCategory,
    /// Financial identifiers (accounts, cards).
    Financial,
    /// Credentials and secrets.
    Credential,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_are_unique_and_stable() {
        assert_eq!(EntityKind::NgNin.label(), "NG_NIN");
        assert_eq!(EntityKind::NgBvn.label(), "NG_BVN");
        // NIN and BVN share a shape but must not share a label.
        assert_ne!(EntityKind::NgNin, EntityKind::NgBvn);
    }

    #[test]
    fn cards_are_financial() {
        assert_eq!(
            EntityKind::NgVerveCard.default_sensitivity(),
            Sensitivity::Financial
        );
    }
}
