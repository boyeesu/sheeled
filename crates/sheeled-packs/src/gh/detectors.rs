//! Detector wiring for the Ghana pack.

use super::patterns::*;
use sheeled_core::{Detector, EntityKind};
use sheeled_detect::{RegexDetector, RegexRule};

pub fn build() -> Vec<Box<dyn Detector>> {
    let rules = vec![
        RegexRule::new(EntityKind::GhCardPin, "gh_card_pin", GH_CARD_PIN),
        RegexRule::new(EntityKind::GhGraTin, "gh_gra_tin", GH_GRA_TIN),
        RegexRule::new(EntityKind::GhPhone, "gh_phone_e164", GH_PHONE_E164),
        RegexRule::new(EntityKind::GhPhone, "gh_phone_national", GH_PHONE_NATIONAL),
    ];
    vec![Box::new(RegexDetector::new("gh_regex", rules))]
}
