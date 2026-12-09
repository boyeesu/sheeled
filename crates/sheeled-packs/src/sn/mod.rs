//! The Senegal country pack.
//!
//! Legal basis: Law No. 2008-12 of 25 January 2008 on the protection of
//! personal data, one of the continent's oldest, regulator the CDP.
//!
//! Senegal's enforcement is procedural rather than punitive: the CDP focuses on
//! declarations and authorisations, and the law has **no mandatory
//! breach-notification duty** — a notable gap Sheeled surfaces rather than
//! papering over.

use crate::simple::SimplePack;
use sheeled_core::{
    EntityKind, EntityRule, Jurisdiction, RegulatorInfo, ScoringPolicy, Uncertainty,
};

/// Build the pack.
pub fn pack() -> SimplePack {
    SimplePack::builder(Jurisdiction::SN, "sn")
        .rule(EntityKind::SnNin, "sn_nin_17", SN_NIN_17)
        .rule(EntityKind::SnNin, "sn_nin_13", SN_NIN_13)
        .rule(EntityKind::SnPhone, "sn_phone_e164", SN_PHONE_E164)
        .rule(EntityKind::SnPhone, "sn_phone_national", SN_PHONE_NATIONAL)
        .anchors(
            EntityKind::SnNin,
            &["NIN", "CNI", "carte", "identité", "identite", "national"],
        )
        .scoring(ScoringPolicy::new(vec![
            EntityRule::anchored(EntityKind::SnNin),
            EntityRule::format_sufficient(EntityKind::SnPhone),
        ]))
        .sensitive(EntityKind::SnNin, sheeled_core::Sensitivity::Personal)
        // Senegal's 2008 law has no statutory breach-notification duty, so the
        // pack reports `None` rather than inventing a 72-hour clock.
        .regulator(RegulatorInfo {
            name: "Commission de Protection des Données Personnelles (CDP)".to_string(),
            law: "Law No. 2008-12 on the protection of personal data".to_string(),
            in_force_since: "2008-01-25".to_string(),
            enforcement_note:
                "An active regulator with a procedural style, focused on declarations and \
                     authorisations rather than heavy penalties. The 2008 law has no mandatory \
                     breach-notification duty."
                    .to_string(),
        })
        .uncertainty(Uncertainty {
            entity: EntityKind::SnNin,
            note: "The current NIN is 17 digits (sex, region, date of birth YYYYMMDD, serial, \
                       check digit), but older digitised cards used a 13-character format. The \
                       check digit's algorithm is not published, so Sheeled validates structure \
                       only."
                .to_string(),
            source: "https://globalids.dev/sn/nin/".to_string(),
        })
        .build()
}

/// Current NIN: 17 digits, leading 1 (male) or 2 (female).
pub const SN_NIN_17: &str = r"\b[12]\d{16}\b";

/// Legacy digitised CNI: 13 characters.
pub const SN_NIN_13: &str = r"\b[12]\d{12}\b";

/// Phone number in E.164 form. Senegal's NSN is 9 digits.
pub const SN_PHONE_E164: &str = r"\+2217[015-9]\d{7}";

/// Phone number in national form with the trunk prefix.
pub const SN_PHONE_NATIONAL: &str = r"\b07[015-9]\d{7}\b";
