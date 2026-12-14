//! The Rwanda country pack.
//!
//! Legal basis: Law No. 058/2021 of 2021 on the protection of personal data
//! and privacy, regulator the National Cyber Security Authority (NCSA).
//!
//! Rwanda is distinctive in two ways: its breach-notification window is
//! **48 hours**, shorter than the 72 hours most regimes use, and its
//! sensitive-data list unusually includes family details and criminal records.
//! Rwanda has ratified the AU Malabo Convention, which Kenya's transfer rules
//! treat as offering appropriate safeguards.

use crate::simple::SimplePack;
use sheeled_core::{EntityKind, EntityRule, Jurisdiction, ScoringPolicy, Uncertainty};

/// Build the pack.
pub fn pack() -> SimplePack {
    SimplePack::builder(Jurisdiction::RW)
            .rule(EntityKind::RwNationalId, "rw_national_id", RW_NATIONAL_ID)
            .rule(EntityKind::RwPhone, "rw_phone_e164", RW_PHONE_E164)
            .rule(EntityKind::RwPhone, "rw_phone_national", RW_PHONE_NATIONAL)
            .anchors(EntityKind::RwNationalId, &["NID", "national-id", "indangamuntu", "NIDA"])
            .scoring(
                ScoringPolicy::new(vec![
                    EntityRule::anchored(EntityKind::RwNationalId),
                    EntityRule::format_sufficient(EntityKind::RwPhone),
                ]),
            )
            .uncertainty(Uncertainty {
                entity: EntityKind::RwNationalId,
                note: "The 16-digit national ID's segment meanings (digit 1 holder status, digits \
                       2-5 year of birth, digit 6 gender as 7/8) come from press reporting, not an \
                       official NIDA specification, and the gender convention is easy to get \
                       backwards. There is no published checksum."
                    .to_string(),
                source: "https://www.ktpress.rw/2025/06/why-are-rwandans-getting-multiple-national-id-numbers-auditor-general-points-to-a-system-flaw/".to_string()})
        .build()
}

/// 16-digit national ID. Structure is best-effort; no checksum.
pub const RW_NATIONAL_ID: &str = r"\b[1-3](?:19|20)\d{2}[78]\d{10}\b";

/// Phone number in E.164 form. Rwanda's NSN is 9 digits.
pub const RW_PHONE_E164: &str = r"\+2507[2389]\d{7}";

/// Phone number in national form with the trunk prefix.
pub const RW_PHONE_NATIONAL: &str = r"\b07[2389]\d{7}\b";
