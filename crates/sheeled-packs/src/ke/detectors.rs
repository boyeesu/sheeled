//! Detector wiring for the Kenya pack.

use super::patterns::*;
use sheeled_core::{Detector, EntityKind};
use sheeled_detect::{RegexDetector, RegexRule};

pub fn build() -> Vec<Box<dyn Detector>> {
    let rules = vec![
        RegexRule::new(EntityKind::KeNationalId, "ke_national_id", KE_NATIONAL_ID),
        RegexRule::new(EntityKind::KeKraPin, "ke_kra_pin", KE_KRA_PIN),
        RegexRule::new(EntityKind::KePhone, "ke_phone_e164", KE_PHONE_E164),
        RegexRule::new(EntityKind::KePhone, "ke_phone_national", KE_PHONE_NATIONAL),
        RegexRule::new(
            EntityKind::KeMpesaPaybill,
            "ke_mpesa_paybill",
            KE_MPESA_SHORTCODE,
        ),
        RegexRule::new(EntityKind::KeMpesaTill, "ke_mpesa_till", KE_MPESA_SHORTCODE),
    ];

    vec![Box::new(RegexDetector::new("ke_regex", rules))]
}
