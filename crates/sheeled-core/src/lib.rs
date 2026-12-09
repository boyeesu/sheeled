//! Sheeled core: the vocabulary every other crate speaks.
//!
//! The design principle is that a detector never returns a trusted `Finding`
//! directly. It emits `Candidate`s carrying `Evidence`, and a `Resolver` decides
//! what is actually a finding. This keeps checksum evidence, structural evidence
//! and context evidence in one place rather than letting each detector guess.

pub mod detector;
pub mod entity;
pub mod error;
pub mod finding;
pub mod jurisdiction;
pub mod pack;
pub mod resolver;
pub mod span;

pub use detector::{Candidate, ChecksumAlgo, Detector, Evidence};
pub use entity::{all_entity_kinds, EntityKind, Sensitivity};
pub use error::SheeledError;
pub use finding::{EvidenceSummary, Finding};
pub use jurisdiction::Jurisdiction;
pub use pack::{
    BreachNotification, CountryPack, PolicyRef, RegulatorInfo, SensitivityRule, Uncertainty,
};
pub use resolver::{
    Confidence, EntityRule, Requirement, Resolver, ScoringPolicy, DEFAULT_NER_THRESHOLD,
};
pub use span::Span;
