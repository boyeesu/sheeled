//! The Ethiopia country pack.
//!
//! Legal basis: Personal Data Protection Proclamation No. 1321/2024, regulator
//! the Ethiopian Communications Authority (ECA).
//!
//! Ethiopia is the clearest "law on paper, no machinery" case: the proclamation
//! took effect on publication in July 2024, and none of its implementing
//! directives had been issued by late 2026. Its obligations are nevertheless
//! binding, and its **hard data-localisation** rule (Article 22) is the most
//! restrictive Sheeled encodes — every controller must store locally collected
//! personal data on a server in Ethiopia.

use crate::simple::SimplePack;
use sheeled_core::{
    BreachNotification, EntityKind, EntityRule, Jurisdiction, RegulatorInfo, ScoringPolicy,
    Uncertainty,
};

/// Build the pack.
pub fn pack() -> SimplePack {
    SimplePack::builder(Jurisdiction::ET, "et")
        .rule(EntityKind::EtFayda, "et_fayda", ET_FAYDA)
        .rule(EntityKind::EtPhone, "et_phone_e164", ET_PHONE_E164)
        .rule(EntityKind::EtPhone, "et_phone_national", ET_PHONE_NATIONAL)
        .anchors(
            EntityKind::EtFayda,
            &["Fayda", "FIN", "NIDP", "national-id", "identification"],
        )
        .scoring(ScoringPolicy::new(vec![
            EntityRule::anchored(EntityKind::EtFayda),
            EntityRule::format_sufficient(EntityKind::EtPhone),
        ]))
        .sensitive(EntityKind::EtFayda, sheeled_core::Sensitivity::Personal)
        .breach_notification(BreachNotification {
            standard: "within 72 hours",
            statutory_hours: Some(72),
            guidance_hours: None,
            note: "Proclamation 1321/2024 arts.43-44: notify the ECA within 72 hours, and the data subject within 72 hours.",
        })
        .regulator(RegulatorInfo {
            name: "Ethiopian Communications Authority (ECA)".to_string(),
            law: "Personal Data Protection Proclamation No. 1321/2024".to_string(),
            in_force_since: "2024-07-24".to_string(),
            enforcement_note:
                "Binding on publication, but the implementing directives are unpublished and \
                     there is no published enforcement yet. Article 22 mandates hard data \
                     localisation, so a self-hosted guardrail is a direct fit."
                    .to_string(),
        })
        .uncertainty(Uncertainty {
            entity: EntityKind::EtFayda,
            note: "The Fayda Identification Number (FIN) is a random 12-digit number that \
                       carries no structure and has no published checksum, so it collides with \
                       bare 12-digit numbers and requires a context anchor."
                .to_string(),
            source: "https://globalids.dev/et/fin/".to_string(),
        })
        .build()
}

/// Fayda Identification Number: 12 random digits, non-zero lead.
pub const ET_FAYDA: &str = r"\b[1-9]\d{11}\b";

/// Phone number in E.164 form. Ethiopia's NSN is 9 digits.
pub const ET_PHONE_E164: &str = r"\+251[97]\d{8}";

/// Phone number in national form with the trunk prefix.
pub const ET_PHONE_NATIONAL: &str = r"\b0[97]\d{8}\b";
