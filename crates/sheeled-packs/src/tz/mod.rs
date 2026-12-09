//! The Tanzania country pack.
//!
//! Legal basis: Personal Data Protection Act 2022 (Act No. 11 of 2022, now
//! Cap. 44), regulator the Personal Data Protection Commission (PDPC).
//!
//! Tanzania's transfer regime is unusually rigid: cross-border transfer
//! requires a **PDPC permit**, and there is no adequacy mechanism and no
//! standard contractual clauses — the permit is the only route. The PDPC began
//! on-site enforcement in 2026.

use crate::simple::SimplePack;
use sheeled_core::{
    BreachNotification, EntityKind, EntityRule, Jurisdiction, RegulatorInfo, ScoringPolicy,
    Uncertainty,
};

/// Build the pack.
pub fn pack() -> SimplePack {
    SimplePack::builder(Jurisdiction::TZ, "tz")
        .rule(EntityKind::TzNida, "tz_nida", TZ_NIDA)
        .rule(EntityKind::TzPhone, "tz_phone_e164", TZ_PHONE_E164)
        .rule(EntityKind::TzPhone, "tz_phone_national", TZ_PHONE_NATIONAL)
        .anchors(
            EntityKind::TzNida,
            &["NIDA", "NIN", "national-id", "kitambulisho"],
        )
        .scoring(ScoringPolicy::new(vec![
            EntityRule::anchored(EntityKind::TzNida),
            EntityRule::format_sufficient(EntityKind::TzPhone),
        ]))
        .sensitive(EntityKind::TzNida, sheeled_core::Sensitivity::Personal)
        .breach_notification(BreachNotification {
            standard: "without undue delay",
            statutory_hours: None,
            guidance_hours: Some(72),
            note: "Tanzania PDPA 2022 s.27(5): no fixed hours; 72h is a working target, not law.",
        })
        .regulator(RegulatorInfo {
            name: "Personal Data Protection Commission (PDPC)".to_string(),
            law: "Personal Data Protection Act 2022 (Cap. 44)".to_string(),
            in_force_since: "2023-05-01".to_string(),
            enforcement_note:
                "Registration mandatory; enforcement began 9 April 2026, with on-site \
                     inspections from 31 August 2026. Cross-border transfer requires a permit; \
                     there is no adequacy or SCC route."
                    .to_string(),
        })
        .uncertainty(Uncertainty {
            entity: EntityKind::TzNida,
            note: "The 20-digit NIDA number's segment meanings (an eight-digit date of birth, \
                       a locality code, a serial) come from a government presentation rather than \
                       an official specification, and there is no published checksum."
                .to_string(),
            source: "https://globalids.dev/tz/nin/".to_string(),
        })
        .build()
}

/// NIDA number: 20 digits, beginning with a plausible year.
pub const TZ_NIDA: &str = r"\b(?:19|20)\d{18}\b";

/// Phone number in E.164 form. Tanzania's NSN is 9 digits.
pub const TZ_PHONE_E164: &str = r"\+255[67]\d{8}";

/// Phone number in national form with the trunk prefix.
pub const TZ_PHONE_NATIONAL: &str = r"\b0[67]\d{8}\b";
