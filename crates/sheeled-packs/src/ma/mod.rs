//! The Morocco country pack.
//!
//! Legal basis: Law No. 09-08 on the protection of individuals with regard to
//! the processing of personal data, regulator the CNDP.
//!
//! Morocco's regulator has the highest institutional capacity in North Africa
//! and secretariats the African network of data-protection authorities
//! (NADPA). It is the only African regulator publicly building an AI-specific
//! framework, which makes it a natural bridge for Francophone Africa.

use crate::simple::SimplePack;
use sheeled_core::{
    EntityKind, EntityRule, Jurisdiction, RegulatorInfo, ScoringPolicy, Uncertainty,
};

/// Build the pack.
pub fn pack() -> SimplePack {
    SimplePack::builder(Jurisdiction::MA, "ma")
            .rule(EntityKind::MaCin, "ma_cin", MA_CIN)
            .rule(EntityKind::MaPhone, "ma_phone_e164", MA_PHONE_E164)
            .rule(EntityKind::MaPhone, "ma_phone_national", MA_PHONE_NATIONAL)
            .anchors(
                EntityKind::MaCin,
                &["CIN", "carte", "identité", "identite", "national-id"],
            )
            .scoring(
                ScoringPolicy::new(vec![
                    EntityRule::anchored(EntityKind::MaCin),
                    EntityRule::format_sufficient(EntityKind::MaPhone),
                ]),
            )
            .sensitive(EntityKind::MaCin, sheeled_core::Sensitivity::Personal)
            // Law 09-08 imposes no breach-notification duty at all — not to the
            // CNDP, not to data subjects — so the pack reports `None` rather
            // than inventing a 72-hour clock.
            .regulator(RegulatorInfo {
                name: "Commission Nationale de contrôle de la protection des Données à caractère Personnel (CNDP)".to_string(),
                law: "Law No. 09-08 on the protection of personal data".to_string(),
                in_force_since: "2009-06-18".to_string(),
                enforcement_note:
                    "Has moved from awareness-raising to enforcement, issuing formal warnings and \
                     action plans across healthcare, banking and e-commerce. Is preparing an \
                     AI-specific framework."
                        .to_string(),
            })
            .uncertainty(Uncertainty {
                entity: EntityKind::MaCin,
                note: "The printed CIN is one to two letters (the issuing office) plus five or six \
                       digits, with no checksum. Morocco also uses a separate internal national \
                       identity number with two alleged Luhn control digits; that claim rests on \
                       a World Bank diagnostic and is not confirmed by the DGSN."
                    .to_string(),
                source: "https://globalids.dev/ma/cin/".to_string(),
            })
        .build()
}

/// Printed CIN: one to two letters then five or six digits.
pub const MA_CIN: &str = r"\b[A-Z]{1,2}\d{5,6}\b";

/// Phone number in E.164 form. Morocco's NSN is 9 digits.
pub const MA_PHONE_E164: &str = r"\+212[5-8]\d{8}";

/// Phone number in national form with the trunk prefix.
pub const MA_PHONE_NATIONAL: &str = r"\b0[5-8]\d{8}\b";
