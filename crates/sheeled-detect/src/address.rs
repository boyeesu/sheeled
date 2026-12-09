//! Postal-address candidate detection.
//!
//! An address is unstructured, but unlike a name it has a strong *structural
//! signal*: a house number or a plot/block marker next to a street-type word
//! ("Street", "Close", "Layout", "Zone"). The detector only emits candidates
//! that carry that signal, so the resolver can treat the address format as
//! self-identifying without a context anchor.
//!
//! Two shapes are recognised:
//!
//! - a numbered street: `12 Adeola Odeku Street`
//! - a plot/block address: `Plot 12, Wuse Zone 5`, `Block 4 Flat 2`
//!
//! Bare place names ("Lagos") are *not* addresses and are left to the NER
//! gazetteer, which can supply them as supporting evidence.

use crate::regex_detector::{RegexDetector, RegexRule};
use sheeled_core::EntityKind;

/// Street types used across the target countries, plus the common
/// abbreviations. Kept as one alternation so a numbered street is one span.
const STREET_TYPES: &str = concat!(
    "Street|St|Road|Rd|Avenue|Ave|Close|Crescent|Cres|Drive|Dr|Way|Lane|Ln|",
    "Boulevard|Blvd|Highway|Hwy|Expressway|Terrace|Place|Plaza|Alley|Park|",
    "Gardens|Grove|Court|Ct|Square|Sq|Ring Road|Bypass"
);

/// `12 Adeola Odeku Street`, `5B Marina Road`.
fn numbered_street() -> String {
    format!(r"\b\d{{1,5}}[A-Za-z]?\s+(?:[A-Z][\w'\u{{2019}}-]+\s+){{0,4}}(?:{STREET_TYPES})\b")
}

/// `Plot 12, Wuse Zone 5`, `Block 4 Flat 2`, `Plot 7 GRA`.
fn plot_address() -> String {
    concat!(
        r"\b(?:Plot|Block|Flat|Suite|Apartment|Apt|House|No)\.?\s*\d{1,5}[A-Za-z]?",
        r"(?:\s*,?\s+[A-Z][\w'\u{2019}-]+){0,3}",
        r"\s+(?:Zone|Layout|Estate|Quarters|GRA|Street|Road|Avenue|Crescent|Close)\b"
    )
    .to_string()
}

/// A detector for postal addresses.
pub fn detector() -> RegexDetector {
    RegexDetector::new(
        "address",
        vec![
            RegexRule::new(EntityKind::Address, "address_street", &numbered_street()),
            RegexRule::new(EntityKind::Address, "address_plot", &plot_address()),
        ],
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use sheeled_core::Detector;

    fn raws(input: &str) -> Vec<String> {
        detector().scan(input).into_iter().map(|c| c.raw).collect()
    }

    #[test]
    fn finds_a_numbered_street() {
        assert_eq!(
            raws("I live at 12 Adeola Odeku Street."),
            ["12 Adeola Odeku Street"]
        );
    }

    #[test]
    fn finds_a_short_numbered_street() {
        assert_eq!(raws("Meet at 5B Marina Road please"), ["5B Marina Road"]);
    }

    #[test]
    fn finds_a_plot_address() {
        assert!(raws("Address: Plot 12, Wuse Zone 5")
            .iter()
            .any(|r| r.contains("Plot 12")));
    }

    #[test]
    fn does_not_match_a_bare_number() {
        // A number with no street type is not an address.
        assert!(raws("The total was 250 naira").is_empty());
    }

    #[test]
    fn does_not_match_a_bare_place() {
        assert!(raws("She lives in Lagos now").is_empty());
    }

    #[test]
    fn does_not_match_a_street_type_alone() {
        assert!(raws("turn down the close please").is_empty());
    }
}
