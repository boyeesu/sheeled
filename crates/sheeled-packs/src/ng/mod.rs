//! The Nigeria country pack — Sheeled's reference implementation.
//!
//! Every other country pack is cloned from this one, so it is deliberately the
//! most complete: all entities, the published NUBAN checksum, the Verve BIN
//! ranges, context anchors and the honest list of uncertainties.
//!
//! Legal basis: Nigeria Data Protection Act 2023 (NDPA), operationalised by the
//! General Application and Implementation Directive (GAID) 2025. The NDPC is
//! the most active data-protection regulator in West Africa; its MultiChoice
//! fine (₦766m) turned specifically on unlawful cross-border transfers.

mod anchors;
pub mod detectors;
mod patterns;
mod scoring;

pub use patterns::*;

use sheeled_core::{CountryPack, Detector, EntityKind, Jurisdiction, ScoringPolicy, Uncertainty};

pub struct NigeriaPack;

impl Default for NigeriaPack {
    fn default() -> Self {
        Self::new()
    }
}

impl NigeriaPack {
    pub fn new() -> Self {
        NigeriaPack
    }
}

impl CountryPack for NigeriaPack {
    fn code(&self) -> Jurisdiction {
        Jurisdiction::NG
    }

    fn detectors(&self) -> Vec<Box<dyn Detector>> {
        detectors::build()
    }

    fn anchors(&self) -> Vec<(EntityKind, Vec<&'static str>)> {
        vec![
            (EntityKind::NgNin, anchors::NIN_ANCHORS.to_vec()),
            (EntityKind::NgBvn, anchors::BVN_ANCHORS.to_vec()),
            (EntityKind::NgTinNrs, anchors::TIN_ANCHORS.to_vec()),
            (EntityKind::NgTinJtb, anchors::TIN_ANCHORS.to_vec()),
            (EntityKind::NgTaxId2026, anchors::TIN_ANCHORS.to_vec()),
            (EntityKind::NgNuban, anchors::NUBAN_ANCHORS.to_vec()),
            (EntityKind::NgVerveCard, anchors::CARD_ANCHORS.to_vec()),
            (EntityKind::NgAfriGoCard, anchors::CARD_ANCHORS.to_vec()),
        ]
    }

    fn scoring(&self) -> ScoringPolicy {
        scoring::policy()
    }

    fn uncertainties(&self) -> Vec<Uncertainty> {
        vec![
            Uncertainty {
                entity: EntityKind::NgNin,
                note: "NIN is a bare 11-digit string with no published checksum; it requires a context anchor.".to_string(),
                source: "https://globalids.dev/ng/nin/".to_string()},
            Uncertainty {
                entity: EntityKind::NgBvn,
                note: "BVN is a bare 11-digit string with no published checksum and is indistinguishable from NIN by format alone.".to_string(),
                source: "https://en.wikipedia.org/wiki/Bank_Verification_Number".to_string()},
            Uncertainty {
                entity: EntityKind::NgTinNrs,
                note: "Nigeria is mid-migration across three TIN formats (legacy NRS, 10-digit JTB, and a 13-digit Tax ID from 2026). None have a published checksum.".to_string(),
                source: "https://www.lookuptax.com/validate/nigeria/tin".to_string()},
            Uncertainty {
                entity: EntityKind::NgAfriGoCard,
                note: "AfriGo's BIN ranges are not authoritatively published, so AfriGo cards are detected by context rather than prefix.".to_string(),
                source: "https://nibss-plc.com.ng/what-is-afrigo-the-domestic-card-scheme-for-a-cashless-nigeria/".to_string()},
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reports_its_jurisdiction() {
        assert_eq!(NigeriaPack::new().code(), Jurisdiction::NG);
    }

    #[test]
    fn has_detectors() {
        assert!(!NigeriaPack::new().detectors().is_empty());
    }
}
