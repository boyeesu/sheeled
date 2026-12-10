//! Concrete detectors.
//!
//! Detectors emit `Candidate`s with evidence; they never decide what is a
//! finding. Three kinds ship here:
//!
//! - `RegexDetector` — pattern-based candidate extraction.
//! - `ChecksumDetector` — applies a published checksum to digit runs.
//! - `StructuralDetector` — validates embedded structure (dates, regions).

pub mod checksum_detector;
pub mod regex_detector;
pub mod schemes;
pub mod secrets;
pub mod universal;

pub mod address;
pub mod person;
pub mod tokenize;

pub use checksum_detector::ChecksumDetector;
pub use regex_detector::{RegexDetector, RegexRule};
pub use schemes::{
    african as african_schemes, all as all_card_schemes, international as international_schemes,
};
pub use secrets as secrets_detector;
pub use universal as universal_detector;
