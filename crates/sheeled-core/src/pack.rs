use crate::detector::Detector;
use crate::entity::EntityKind;
use crate::jurisdiction::Jurisdiction;
use crate::resolver::ScoringPolicy;
use serde::{Deserialize, Serialize};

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

/// The contributor-facing country-pack interface.
///
/// A pack is a jurisdiction's **personal-data formats**: the regexes, checksums
/// and anchoring rules that recognise that country's identifiers. Implementing
/// this trait is all that is needed to add a country. No core changes are
/// required.
pub trait CountryPack: Send + Sync {
    fn code(&self) -> Jurisdiction;
    fn detectors(&self) -> Vec<Box<dyn Detector>>;
    fn scoring(&self) -> ScoringPolicy;
    /// Anchor keywords per entity, used to disambiguate bare digit strings.
    fn anchors(&self) -> Vec<(EntityKind, Vec<&'static str>)>;
    fn uncertainties(&self) -> Vec<Uncertainty>;
}
