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
use sheeled_core::{EntityKind, EntityRule, Jurisdiction, ScoringPolicy, Uncertainty};

/// Build the pack.
pub fn pack() -> SimplePack {
    SimplePack::builder(Jurisdiction::ET)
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
