//! The Ghana country pack.
//!
//! Legal basis: the Data Protection Act 2012 (Act 843). Ghana has ratified the
//! AU Malabo Convention (2019), which matters because Kenya's transfer rules
//! treat Malabo ratifiers as offering appropriate safeguards.
//!
//! Ghana's identifiers are unusually well-structured by African standards: the
//! Ghana Card PIN has a `GHA-` prefix and a trailing check character, and the
//! GRA TIN has a documented prefix scheme. However, neither check character's
//! algorithm is published, so both are treated as unconfirmed.

mod anchors;
mod detectors;
mod patterns;
mod scoring;

pub use patterns::*;

use sheeled_core::{
    BreachNotification, CountryPack, Detector, EntityKind, Jurisdiction, PolicyRef, RegulatorInfo,
    ScoringPolicy, SensitivityRule, Uncertainty,
};

pub struct GhanaPack;

impl Default for GhanaPack {
    fn default() -> Self {
        Self::new()
    }
}

impl GhanaPack {
    pub fn new() -> Self {
        GhanaPack
    }
}

impl CountryPack for GhanaPack {
    fn code(&self) -> Jurisdiction {
        Jurisdiction::GH
    }

    fn detectors(&self) -> Vec<Box<dyn Detector>> {
        detectors::build()
    }

    fn scoring(&self) -> ScoringPolicy {
        scoring::policy()
    }

    fn anchors(&self) -> Vec<(EntityKind, Vec<&'static str>)> {
        vec![
            (EntityKind::GhCardPin, anchors::CARD_ANCHORS.to_vec()),
            (EntityKind::GhGraTin, anchors::TIN_ANCHORS.to_vec()),
        ]
    }

    fn sensitive_categories(&self) -> Vec<SensitivityRule> {
        vec![SensitivityRule {
            entity: EntityKind::GhCardPin,
            sensitivity: sheeled_core::Sensitivity::Personal,
        }]
    }

    fn transfer_policy(&self) -> PolicyRef {
        PolicyRef { bundle: "gh" }
    }

    fn breach_notification(&self) -> Option<BreachNotification> {
        // Act 843 s.31: no statutory hours — "as soon as reasonably
        // practicable". The DPC's own guidance expects 72h where feasible, so
        // 72 is carried as guidance, not law.
        Some(BreachNotification {
            standard: "as soon as reasonably practicable",
            statutory_hours: None,
            guidance_hours: Some(72),
            note:
                "Ghana Act 843 s.31: no statutory hours; DPC guidance expects 72h where feasible.",
        })
    }

    fn regulator(&self) -> RegulatorInfo {
        RegulatorInfo {
            name: "Data Protection Commission (Ghana)".to_string(),
            law: "Data Protection Act 2012 (Act 843)".to_string(),
            in_force_since: "2012-10-16".to_string(),
            enforcement_note:
                "Registration is mandatory and enforceable, but the Commission cannot directly \
                 fine: prosecutions route through the police and courts, which is slow. A 2025 \
                 Bill would grant direct sanctioning powers."
                    .to_string(),
        }
    }

    fn uncertainties(&self) -> Vec<Uncertainty> {
        vec![
            Uncertainty {
                entity: EntityKind::GhCardPin,
                note: "The Ghana Card PIN's trailing check character exists but its algorithm is \
                       not officially published, so Sheeled validates the format and not the \
                       check character. The serial is 8 or 9 digits depending on the source \
                       (the NIA shows 9; the OECD TIN specification says 8 or 9), and non-citizen \
                       cards use the holder's country code instead of GHA and are not matched."
                    .to_string(),
                source: "https://www.oecd.org/content/dam/oecd/en/topics/policy-issue-focus/aeoi/ghana-tin.pdf".to_string(),
            },
            Uncertainty {
                entity: EntityKind::GhGraTin,
                note:
                    "The GRA TIN's check character is present but its algorithm is not published. \
                       Note that since April 2021 the Ghana Card PIN is the individual's TIN."
                        .to_string(),
                source: "https://www.lookuptax.com/validate/ghana/tin".to_string(),
            },
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pack_metadata() {
        let p = GhanaPack::new();
        assert_eq!(p.code(), Jurisdiction::GH);
        assert!(p.code().ratified_malabo());
    }
}
