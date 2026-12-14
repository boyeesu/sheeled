//! The Egypt country pack.
//!
//! Legal basis: Personal Data Protection Law No. 151 of 2020, which became
//! fully enforceable only on 1 November 2026 when the compliance grace period
//! expired. Egypt's regime is the strictest of Sheeled's tier-1 set: sensitive
//! data needs a PDPC licence, and cross-border transfer is prohibited unless
//! the destination offers protection "not less than" Egypt's and the controller
//! holds a licence.
//!
//! The 14-digit national ID is structurally rich — it carries a century digit,
//! a date of birth and a governorate code — so Sheeled can validate its
//! structure strongly even though the check digit's algorithm is unpublished.

mod anchors;
mod detectors;
mod patterns;
mod scoring;

pub use patterns::*;

use sheeled_core::{CountryPack, Detector, EntityKind, Jurisdiction, ScoringPolicy, Uncertainty};

pub struct EgyptPack;

impl Default for EgyptPack {
    fn default() -> Self {
        Self::new()
    }
}

impl EgyptPack {
    pub fn new() -> Self {
        EgyptPack
    }
}

impl CountryPack for EgyptPack {
    fn code(&self) -> Jurisdiction {
        Jurisdiction::EG
    }

    fn detectors(&self) -> Vec<Box<dyn Detector>> {
        detectors::build()
    }

    fn scoring(&self) -> ScoringPolicy {
        scoring::policy()
    }

    fn anchors(&self) -> Vec<(EntityKind, Vec<&'static str>)> {
        vec![(EntityKind::EgMeezaCard, anchors::CARD_ANCHORS.to_vec())]
    }

    fn uncertainties(&self) -> Vec<Uncertainty> {
        vec![
            Uncertainty {
                entity: EntityKind::EgNationalId,
                note: "The Egyptian national ID's check digit exists but its algorithm is not \
                       published. Sheeled validates the century digit, the date of birth and the \
                       governorate code instead."
                    .to_string(),
                source: "https://globalids.dev/eg/national-id/".to_string(),
            },
            Uncertainty {
                entity: EntityKind::EgMeezaCard,
                note: "Only one Meeza BIN range (507803) is confirmed; roughly four exist. Meeza \
                       cards are therefore detected by context rather than prefix."
                    .to_string(),
                source: "https://binlist.io/507803/".to_string(),
            },
            Uncertainty {
                entity: EntityKind::EgNationalId,
                note: "Egypt has not published its list of adequate destinations, so this bundle \
                       requires an explicit licence basis for any cross-border transfer."
                    .to_string(),
                source: "https://pdpc.gov.eg/".to_string(),
            },
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reports_its_jurisdiction() {
        assert_eq!(EgyptPack::new().code(), Jurisdiction::EG);
    }

    #[test]
    fn has_detectors() {
        assert!(!EgyptPack::new().detectors().is_empty());
    }
}
