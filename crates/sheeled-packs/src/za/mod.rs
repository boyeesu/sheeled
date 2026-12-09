//! The South Africa country pack.
//!
//! Legal basis: the Protection of Personal Information Act 2013 (POPIA), fully
//! effective from 1 July 2020, and Africa's most mature data-protection regime.
//!
//! South Africa gives Sheeled its strongest detector: the 13-digit ID number
//! embeds a date of birth and carries a **Luhn** check digit, so it can fire on
//! checksum plus structure without any context. POPIA is also not
//! extraterritorial in the GDPR sense — it governs processing within South
//! Africa.

mod anchors;
mod detectors;
mod patterns;
mod scoring;

pub use patterns::*;

use sheeled_core::{
    BreachNotification, CountryPack, Detector, EntityKind, Jurisdiction, PolicyRef, RegulatorInfo,
    ScoringPolicy, SensitivityRule, Uncertainty,
};

pub struct SouthAfricaPack;

impl Default for SouthAfricaPack {
    fn default() -> Self {
        Self::new()
    }
}

impl SouthAfricaPack {
    pub fn new() -> Self {
        SouthAfricaPack
    }
}

impl CountryPack for SouthAfricaPack {
    fn code(&self) -> Jurisdiction {
        Jurisdiction::ZA
    }

    fn detectors(&self) -> Vec<Box<dyn Detector>> {
        detectors::build()
    }

    fn scoring(&self) -> ScoringPolicy {
        scoring::policy()
    }

    fn anchors(&self) -> Vec<(EntityKind, Vec<&'static str>)> {
        vec![
            (EntityKind::SaTaxRef, anchors::TAX_ANCHORS.to_vec()),
            (EntityKind::SaPassport, anchors::PASSPORT_ANCHORS.to_vec()),
        ]
    }

    fn sensitive_categories(&self) -> Vec<SensitivityRule> {
        vec![SensitivityRule {
            entity: EntityKind::SaIdNumber,
            sensitivity: sheeled_core::Sensitivity::Personal,
        }]
    }

    fn transfer_policy(&self) -> PolicyRef {
        PolicyRef { bundle: "za" }
    }

    fn breach_notification(&self) -> Option<BreachNotification> {
        // POPIA s.22: no fixed number of hours. The 72-hour figure is the
        // GDPR's and has no statutory force in South Africa, so none is
        // encoded; 72h would be an internal target only.
        Some(BreachNotification {
            standard: "as soon as reasonably possible",
            statutory_hours: None,
            guidance_hours: None,
            note: "POPIA s.22: notify the Regulator and the data subject as soon as reasonably possible; no fixed hours.",
        })
    }

    fn regulator(&self) -> RegulatorInfo {
        RegulatorInfo {
            name: "The Information Regulator (South Africa)".to_string(),
            law: "Protection of Personal Information Act 2013 (POPIA)".to_string(),
            in_force_since: "2020-07-01".to_string(),
            enforcement_note:
                "Mature and increasingly litigious. Security-compromise notifications rose to \
                 2,898 in 2025/26; administrative fines reach R10m."
                    .to_string(),
        }
    }

    fn uncertainties(&self) -> Vec<Uncertainty> {
        vec![
            Uncertainty {
                entity: EntityKind::SaIdNumber,
                note: "Sources disagree on the legacy race digit (8 or 9). Sheeled does not \
                       hard-require it; it relies on the Luhn check and a valid date of birth, \
                       and treats 8/9 as a soft signal."
                    .to_string(),
                source: "https://en.wikipedia.org/wiki/South_African_identity_card".to_string(),
            },
            Uncertainty {
                entity: EntityKind::SaPassport,
                note: "South African passport numbers follow ICAO 9303 machine-readable rules but \
                       have no fixed published pattern, so they are detected by context only."
                    .to_string(),
                source: "https://www.icao.int/publications/pages/publication.aspx?docnum=9303"
                    .to_string(),
            },
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pack_metadata() {
        let p = SouthAfricaPack::new();
        assert_eq!(p.code(), Jurisdiction::ZA);
        assert_eq!(p.transfer_policy().bundle, "za");
    }
}
