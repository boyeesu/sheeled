//! The Kenya country pack.
//!
//! Legal basis: Data Protection Act 2019 (No. 24 of 2019) and the General
//! Regulations 2021. The Office of the Data Protection Commissioner (ODPC) is
//! the most procedurally active African regulator, and Kenya treats Malabo
//! Convention ratifiers as offering "appropriate safeguards" for transfers.
//!
//! Kenya has no published checksum for any of its identifiers: the national ID
//! is a sequential 7-8 digit number, and the KRA PIN's trailing letter is
//! described as a check character but the algorithm is not public. Both
//! therefore require a context anchor.

mod anchors;
mod detectors;
mod patterns;
mod scoring;

pub use patterns::*;

use sheeled_core::{
    BreachNotification, CountryPack, Detector, EntityKind, Jurisdiction, PolicyRef, RegulatorInfo,
    ScoringPolicy, SensitivityRule, Uncertainty,
};

pub struct KenyaPack;

impl Default for KenyaPack {
    fn default() -> Self {
        Self::new()
    }
}

impl KenyaPack {
    pub fn new() -> Self {
        KenyaPack
    }
}

impl CountryPack for KenyaPack {
    fn code(&self) -> Jurisdiction {
        Jurisdiction::KE
    }

    fn detectors(&self) -> Vec<Box<dyn Detector>> {
        detectors::build()
    }

    fn scoring(&self) -> ScoringPolicy {
        scoring::policy()
    }

    fn anchors(&self) -> Vec<(EntityKind, Vec<&'static str>)> {
        vec![
            (EntityKind::KeNationalId, anchors::ID_ANCHORS.to_vec()),
            (EntityKind::KeKraPin, anchors::KRA_ANCHORS.to_vec()),
            (
                EntityKind::KeMpesaPaybill,
                anchors::PAYBILL_ANCHORS.to_vec(),
            ),
            (EntityKind::KeMpesaTill, anchors::TILL_ANCHORS.to_vec()),
        ]
    }

    fn sensitive_categories(&self) -> Vec<SensitivityRule> {
        vec![
            SensitivityRule {
                entity: EntityKind::KeNationalId,
                sensitivity: sheeled_core::Sensitivity::Personal,
            },
            SensitivityRule {
                entity: EntityKind::KeKraPin,
                sensitivity: sheeled_core::Sensitivity::Personal,
            },
        ]
    }

    fn transfer_policy(&self) -> PolicyRef {
        PolicyRef { bundle: "ke" }
    }

    fn breach_notification(&self) -> Option<BreachNotification> {
        // DPA 2019 s.43: 72 hours to the ODPC; processors tell controllers
        // within 48 hours.
        Some(BreachNotification {
            standard: "within 72 hours",
            statutory_hours: Some(72),
            guidance_hours: None,
            note: "Kenya DPA 2019 s.43: notify the ODPC within 72 hours; processors tell controllers within 48 hours.",
        })
    }

    fn regulator(&self) -> RegulatorInfo {
        RegulatorInfo {
            name: "Office of the Data Protection Commissioner (ODPC)".to_string(),
            law: "Kenya Data Protection Act 2019 + General Regulations 2021".to_string(),
            in_force_since: "2019-11-25".to_string(),
            enforcement_note:
                "Highly active: over 110 determinations in 2025, mostly fines and compensation. \
                 Kenya positively concluded EU adequacy talks in November 2026."
                    .to_string(),
        }
    }

    fn uncertainties(&self) -> Vec<Uncertainty> {
        vec![
            Uncertainty {
                entity: EntityKind::KeNationalId,
                note: "The Kenyan national ID is a sequential 7-8 digit number with no checksum; 7-8 digits collide with counts, amounts and years, so a context anchor is mandatory."
                    .to_string(),
                source: "https://globalids.dev/ke/id/".to_string(),
            },
            Uncertainty {
                entity: EntityKind::KeKraPin,
                note: "The KRA PIN's trailing letter is described as a check character, but KRA has not published the algorithm, so Sheeled treats it as format-only."
                    .to_string(),
                source: "https://www.lookuptax.com/validate/kenya/pin".to_string(),
            },
            Uncertainty {
                entity: EntityKind::KeMpesaPaybill,
                note: "M-Pesa paybill and till numbers are 5-6 digit business identifiers with no fixed published format; they are detected only with an explicit keyword."
                    .to_string(),
                source: "https://www.safaricom.co.ke/".to_string(),
            },
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pack_metadata() {
        let p = KenyaPack::new();
        assert_eq!(p.code(), Jurisdiction::KE);
        assert_eq!(p.transfer_policy().bundle, "ke");
    }

    #[test]
    fn has_detectors() {
        assert!(!KenyaPack::new().detectors().is_empty());
    }
}
