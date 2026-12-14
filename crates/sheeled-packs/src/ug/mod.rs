//! The Uganda country pack.
//!
//! Legal basis: Data Protection and Privacy Act 2019 (Cap. 97) and the
//! Regulations 2021, regulator the Personal Data Protection Office (PDPO).
//!
//! Two things make Uganda distinctive. The Act is **extraterritorial** — it
//! applies to anyone processing Ugandan citizens' data, and the PDPO has
//! enforced that against Google and Meta. And the regulator **cannot itself
//! impose fines**: it issues declaratory orders and must route compensation
//! claims through the courts, so its practical teeth are weaker than its
//! statute suggests.

use crate::simple::SimplePack;
use sheeled_core::{EntityKind, EntityRule, Jurisdiction, ScoringPolicy, Uncertainty};

/// Build the pack.
pub fn pack() -> SimplePack {
    SimplePack::builder(Jurisdiction::UG)
        .rule(EntityKind::UgNin, "ug_nin", UG_NIN)
        .rule(EntityKind::UgPhone, "ug_phone_e164", UG_PHONE_E164)
        .rule(EntityKind::UgPhone, "ug_phone_national", UG_PHONE_NATIONAL)
        .anchors(
            EntityKind::UgNin,
            &["NIN", "NIRA", "national-id", "identification"],
        )
        .scoring(ScoringPolicy::new(vec![
            EntityRule::anchored(EntityKind::UgNin),
            EntityRule::format_sufficient(EntityKind::UgPhone),
        ]))
        .uncertainty(Uncertainty {
            entity: EntityKind::UgNin,
            note: "The 14-character NIN begins with a class-and-sex prefix (CM male citizen, \
                       CF female citizen). The claim that characters 3-4 encode the year of birth \
                       comes from a third-party decoder, not an official NIRA specification, and \
                       there is no checksum."
                .to_string(),
            source: "https://globalids.dev/ug/nin/".to_string(),
        })
        .build()
}

/// National ID Number: two-letter prefix then 12 alphanumeric characters.
pub const UG_NIN: &str = r"\bC[MF][0-9A-Z]{12}\b";

/// Phone number in E.164 form. Uganda's NSN is 9 digits.
pub const UG_PHONE_E164: &str = r"\+2567\d{8}";

/// Phone number in national form with the trunk prefix.
pub const UG_PHONE_NATIONAL: &str = r"\b07\d{8}\b";
