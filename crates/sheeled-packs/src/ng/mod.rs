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

use sheeled_core::{
    BreachNotification, CountryPack, Detector, EntityKind, Jurisdiction, PolicyRef, RegulatorInfo,
    ScoringPolicy, SensitivityRule, Uncertainty,
};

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

    fn sensitive_categories(&self) -> Vec<SensitivityRule> {
        // Under the NDPA, biometric, health and genetic data are special
        // categories. Sheeled currently classifies the identifiers it detects;
        // keyword-based special-category detection lives in the policies crate.
        vec![
            SensitivityRule {
                entity: EntityKind::NgNin,
                sensitivity: sheeled_core::Sensitivity::Personal,
            },
            SensitivityRule {
                entity: EntityKind::NgBvn,
                sensitivity: sheeled_core::Sensitivity::Financial,
            },
            SensitivityRule {
                entity: EntityKind::NgNuban,
                sensitivity: sheeled_core::Sensitivity::Financial,
            },
        ]
    }

    fn transfer_policy(&self) -> PolicyRef {
        PolicyRef { bundle: "ng" }
    }

    fn breach_notification(&self) -> Option<BreachNotification> {
        // NDPA 2023 s.40: 72 hours to the Commission.
        Some(BreachNotification {
            standard: "within 72 hours",
            statutory_hours: Some(72),
            guidance_hours: None,
            note: "NDPA 2023 s.40: notify the NDPC within 72 hours of awareness.",
        })
    }

    fn regulator(&self) -> RegulatorInfo {
        RegulatorInfo {
            name: "Nigeria Data Protection Commission (NDPC)".to_string(),
            law: "Nigeria Data Protection Act 2023 (NDPA) + GAID 2025".to_string(),
            in_force_since: "2023-06-12".to_string(),
            enforcement_note:
                "Actively enforced. Compliance notices were issued to 1,368+ organisations in 2025; \
                 penalties reach the greater of ₦10m or 2% of annual gross revenue."
                    .to_string(),
        }
    }

    fn uncertainties(&self) -> Vec<Uncertainty> {
        vec![
            Uncertainty {
                entity: EntityKind::NgNin,
                note: "NIN is a bare 11-digit string with no published checksum; it requires a context anchor.".to_string(),
                source: "https://globalids.dev/ng/nin/".to_string(),
            },
            Uncertainty {
                entity: EntityKind::NgBvn,
                note: "BVN is a bare 11-digit string with no published checksum and is indistinguishable from NIN by format alone.".to_string(),
                source: "https://en.wikipedia.org/wiki/Bank_Verification_Number".to_string(),
            },
            Uncertainty {
                entity: EntityKind::NgTinNrs,
                note: "Nigeria is mid-migration across three TIN formats (legacy NRS, 10-digit JTB, and a 13-digit Tax ID from 2026). None have a published checksum.".to_string(),
                source: "https://www.lookuptax.com/validate/nigeria/tin".to_string(),
            },
            Uncertainty {
                entity: EntityKind::NgAfriGoCard,
                note: "AfriGo's BIN ranges are not authoritatively published, so AfriGo cards are detected by context rather than prefix.".to_string(),
                source: "https://nibss-plc.com.ng/what-is-afrigo-the-domestic-card-scheme-for-a-cashless-nigeria/".to_string(),
            },
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pack_metadata() {
        let p = NigeriaPack::new();
        assert_eq!(p.code(), Jurisdiction::NG);
        let breach = p.breach_notification().expect("NG sets a breach window");
        assert_eq!(breach.statutory_hours, Some(72));
        assert_eq!(breach.planning_hours(), Some(72));
        assert_eq!(p.transfer_policy().bundle, "ng");
    }

    #[test]
    fn has_detectors() {
        let p = NigeriaPack::new();
        assert!(!p.detectors().is_empty());
    }
}
