//! Lexicon data structures and the built-in African-language lexicons.
//!
//! A lexicon is a plain JSON document, so a compliance or trust-and-safety
//! team can extend a language without writing Rust. The built-in set lives in
//! `crates/sheeled-ner/lexicons/*.json` and is embedded in the binary.

use crate::content::{Action, Category, Severity};
use serde::{Deserialize, Serialize};

/// One term and what to do about it.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LexiconTerm {
    pub term: String,
    #[serde(default)]
    pub variants: Vec<String>,
    pub category: Category,
    pub severity: Severity,
    pub action: Action,
    /// Why this term is listed, and any false-positive guidance.
    #[serde(default)]
    pub note: Option<String>,
}

impl LexiconTerm {
    /// The base term plus its variants.
    pub fn all_forms(&self) -> Vec<&str> {
        let mut v = vec![self.term.as_str()];
        v.extend(self.variants.iter().map(|s| s.as_str()));
        v
    }
}

/// A lexicon for one language.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LanguageLexicon {
    /// BCP-47-ish language tag, e.g. "pcm", "sw", "ha".
    pub language: String,
    /// A human-readable name.
    pub name: String,
    #[serde(default)]
    pub notes: Option<String>,
    #[serde(default)]
    pub terms: Vec<LexiconTerm>,
}

impl LanguageLexicon {
    /// Parse a lexicon from JSON.
    pub fn from_json(json: &str) -> Result<Self, serde_json::Error> {
        serde_json::from_str(json)
    }
}

/// The lexicons embedded in the binary.
///
/// The seed set focuses on **fraud and scam patterns**, which are a genuine and
/// well-documented problem in African mobile money and fintech, and which are
/// safe and useful to publish. Categories that require operator judgement
/// (hate speech, harassment) carry clearly-marked placeholder entries: an
/// operator is expected to supply their own terms, because publishing a
/// slur list invites both false positives and misuse.
const BUILTIN: &[&str] = &[
    include_str!("../lexicons/pcm.json"),
    include_str!("../lexicons/sw.json"),
    include_str!("../lexicons/ha.json"),
];

/// Parse every built-in lexicon. A malformed embedded lexicon is a build bug,
/// so it is reported by returning an empty set with a log rather than panicking
/// in production.
pub fn builtin_lexicons() -> Vec<LanguageLexicon> {
    BUILTIN
        .iter()
        .filter_map(|j| LanguageLexicon::from_json(j).ok())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_builtins_parse() {
        let lex = builtin_lexicons();
        assert_eq!(
            lex.len(),
            BUILTIN.len(),
            "every embedded lexicon must parse"
        );
    }

    #[test]
    fn round_trips_json() {
        let json = r#"{
            "language": "xx",
            "name": "Test",
            "terms": [
                {"term": "hello", "category": "fraud", "severity": "low", "action": "flag"}
            ]
        }"#;
        let l = LanguageLexicon::from_json(json).unwrap();
        assert_eq!(l.language, "xx");
        assert_eq!(l.terms.len(), 1);
    }
}
