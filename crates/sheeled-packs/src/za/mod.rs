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

use sheeled_core::{CountryPack, Detector, EntityKind, Jurisdiction, ScoringPolicy, Uncertainty};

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
    fn reports_its_jurisdiction() {
        assert_eq!(SouthAfricaPack::new().code(), Jurisdiction::ZA);
    }

    #[test]
    fn has_detectors() {
        assert!(!SouthAfricaPack::new().detectors().is_empty());
    }
}
