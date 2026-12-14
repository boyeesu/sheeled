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
use sheeled_core::{EntityKind, EntityRule, Jurisdiction, ScoringPolicy, Uncertainty};

/// Build the pack.
pub fn pack() -> SimplePack {
    SimplePack::builder(Jurisdiction::TZ)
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
