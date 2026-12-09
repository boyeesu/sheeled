use crate::detector::Detector;
use crate::entity::{EntityKind, Sensitivity};
use crate::jurisdiction::Jurisdiction;
use crate::resolver::ScoringPolicy;
use serde::{Deserialize, Serialize};

/// A reference to a Rego policy bundle that ships with a country pack.
#[derive(Clone, Debug)]
pub struct PolicyRef {
    /// Logical bundle name, e.g. "ng".
    pub bundle: &'static str,
}

/// Regulator metadata for a jurisdiction, surfaced in audit records and docs.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct RegulatorInfo {
    pub name: String,
    pub law: String,
    pub in_force_since: String,
    /// A short, honest note on how actively it is enforced.
    pub enforcement_note: String,
}

/// An entity format or rule that is not authoritatively confirmed.
///
/// These are surfaced on findings rather than silently dropped, so that
/// operators know which detections to treat with caution.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Uncertainty {
    pub entity: EntityKind,
    pub note: String,
    pub source: String,
}

/// How a jurisdiction's law actually frames personal-data-breach notification.
///
/// Many African regimes do *not* fix a number of hours. POPIA says "as soon as
/// reasonably possible"; Uganda's DPPA says "immediately"; Tanzania's PDPA says
/// "without undue delay"; Morocco's Law 09-08 and Senegal's Law 2008-12 impose
/// no duty at all. Encoding a bare 72-hour figure for those would be a
/// fabricated fact, so the standard is preserved in the law's own terms and a
/// numeric clock is only carried when the statute fixes one.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize, PartialEq, Eq)]
pub struct BreachNotification {
    /// The notification standard, in the law's own words (e.g. "within 72
    /// hours", "immediately", "as soon as reasonably possible", "none").
    pub standard: &'static str,
    /// The statutory deadline in hours, when the law fixes one.
    pub statutory_hours: Option<u32>,
    /// A regulator's *non-statutory* working expectation, when one is published.
    /// Never present the value here as if it were law.
    pub guidance_hours: Option<u32>,
    /// A short, honest note on the basis and section.
    pub note: &'static str,
}

impl BreachNotification {
    /// The number an operator should plan against: the statutory clock if the
    /// law sets one, otherwise the regulator's published working expectation.
    /// This is a planning aid, not a statement of law.
    pub fn planning_hours(&self) -> Option<u32> {
        self.statutory_hours.or(self.guidance_hours)
    }
}

/// A sensitivity rule: which entity maps to which sensitivity class under this
/// jurisdiction's law.
#[derive(Clone, Debug)]
pub struct SensitivityRule {
    pub entity: EntityKind,
    pub sensitivity: Sensitivity,
}

/// The contributor-facing country-pack interface.
///
/// Implementing this trait plus dropping a `.rego` bundle is all that is needed
/// to add a country. No core changes are required.
pub trait CountryPack: Send + Sync {
    fn code(&self) -> Jurisdiction;
    fn detectors(&self) -> Vec<Box<dyn Detector>>;
    fn scoring(&self) -> ScoringPolicy;
    /// Anchor keywords per entity, used to disambiguate bare digit strings.
    fn anchors(&self) -> Vec<(EntityKind, Vec<&'static str>)>;
    fn sensitive_categories(&self) -> Vec<SensitivityRule>;
    fn transfer_policy(&self) -> PolicyRef;
    /// The jurisdiction's breach-notification rule, as the law states it.
    /// `None` means the law imposes no such duty (Morocco, Senegal).
    fn breach_notification(&self) -> Option<BreachNotification>;
    fn regulator(&self) -> RegulatorInfo;
    fn uncertainties(&self) -> Vec<Uncertainty>;
}
