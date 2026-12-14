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

use sheeled_core::{CountryPack, Detector, EntityKind, Jurisdiction, ScoringPolicy, Uncertainty};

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

    fn uncertainties(&self) -> Vec<Uncertainty> {
        vec![
            Uncertainty {
                entity: EntityKind::KeNationalId,
                note: "The Kenyan national ID is a sequential 7-8 digit number with no checksum; 7-8 digits collide with counts, amounts and years, so a context anchor is mandatory."
                    .to_string(),
                source: "https://globalids.dev/ke/id/".to_string()},
            Uncertainty {
                entity: EntityKind::KeKraPin,
                note: "The KRA PIN's trailing letter is described as a check character, but KRA has not published the algorithm, so Sheeled treats it as format-only."
                    .to_string(),
                source: "https://www.lookuptax.com/validate/kenya/pin".to_string()},
            Uncertainty {
                entity: EntityKind::KeMpesaPaybill,
                note: "M-Pesa paybill and till numbers are 5-6 digit business identifiers with no fixed published format; they are detected only with an explicit keyword."
                    .to_string(),
                source: "https://www.safaricom.co.ke/".to_string()},
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reports_its_jurisdiction() {
        assert_eq!(KenyaPack::new().code(), Jurisdiction::KE);
    }

    #[test]
    fn has_detectors() {
        assert!(!KenyaPack::new().detectors().is_empty());
    }
}
