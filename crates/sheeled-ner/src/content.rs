//! Content safety for African languages.
//!
//! English-centric toxicity models misfire badly on African text: they flag
//! reclaimed in-group usage, miss code-switched slurs, and misread Pidgin
//! intensifiers. This module takes the opposite approach — a **curated,
//! per-language lexicon** that is auditable, offline and honest about its own
//! limits.
//!
//! The lexicon is a *starter set*. It is not a complete classifier, and the
//! design says so: a hit is a signal with a severity and an action, and the
//! default action for anything ambiguous is `Flag`, not `Block`.
//!
//! Terms are stored as a small JSON-like structure in [`lexicon`] so
//! contributors can extend a language without touching Rust.

use crate::lexicon::{builtin_lexicons, LanguageLexicon};
use serde::{Deserialize, Serialize};

/// The category a term belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Category {
    HateSpeech,
    Harassment,
    SelfHarm,
    Sexual,
    Violence,
    /// Fraud and scam patterns, which are a large real-world problem in
    /// African fintech and worth their own category.
    Fraud,
}

/// How severe a hit is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Low,
    Medium,
    High,
}

/// What to do about a hit.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Action {
    /// Report only; never block. The default for anything ambiguous.
    Flag,
    /// Redact the term.
    Redact,
    /// Block the whole payload.
    Block,
}

/// A content-safety hit.
#[derive(Clone, Debug, PartialEq)]
pub struct ContentHit {
    pub term: String,
    pub language: String,
    pub category: Category,
    pub severity: Severity,
    pub action: Action,
    /// Character offset of the hit in the input.
    pub start: usize,
    pub end: usize,
}

/// A language-aware content-safety checker built from one or more lexicons.
pub struct ContentChecker {
    lexicons: Vec<LanguageLexicon>,
}

impl Default for ContentChecker {
    fn default() -> Self {
        Self::new()
    }
}

impl ContentChecker {
    /// A checker loaded with the built-in African-language lexicons.
    pub fn new() -> Self {
        Self {
            lexicons: builtin_lexicons(),
        }
    }

    /// A checker with no lexicons, so every check is a no-op.
    pub fn empty() -> Self {
        Self {
            lexicons: Vec::new(),
        }
    }

    pub fn add_lexicon(&mut self, lex: LanguageLexicon) {
        self.lexicons.push(lex);
    }

    pub fn languages(&self) -> Vec<&str> {
        self.lexicons.iter().map(|l| l.language.as_str()).collect()
    }

    /// Scan text, returning every hit from every loaded lexicon.
    ///
    /// Matching is case-insensitive on whole tokens. It is deliberately naive:
    /// no stemming, no fuzzy matching, because a false block is worse than a
    /// missed hit in this domain.
    pub fn scan(&self, input: &str) -> Vec<ContentHit> {
        let lower = input.to_lowercase();
        let mut hits = Vec::new();

        for lex in &self.lexicons {
            for term in &lex.terms {
                for variant in term.all_forms() {
                    if variant.is_empty() {
                        continue;
                    }
                    let v = variant.to_lowercase();
                    let mut from = 0usize;
                    while let Some(rel) = lower[from..].find(&v) {
                        let start = from + rel;
                        let end = start + v.len();
                        if is_token_boundary(&lower, start, end) {
                            hits.push(ContentHit {
                                term: variant.to_string(),
                                language: lex.language.clone(),
                                category: term.category,
                                severity: term.severity,
                                action: term.action,
                                start,
                                end,
                            });
                        }
                        from = end;
                        if from >= lower.len() {
                            break;
                        }
                    }
                }
            }
        }

        hits.sort_by_key(|h| h.start);
        hits
    }

    /// The strongest action any hit warrants, if any.
    pub fn strongest_action(&self, input: &str) -> Option<Action> {
        let hits = self.scan(input);
        let mut strongest = None;
        for h in hits {
            strongest = Some(match (strongest, h.action) {
                (Some(Action::Block), _) | (_, Action::Block) => Action::Block,
                (Some(Action::Redact), _) | (_, Action::Redact) => Action::Redact,
                _ => Action::Flag,
            });
        }
        strongest
    }
}

/// True when the match at `[start, end)` is a whole token, not part of a longer
/// word.
fn is_token_boundary(s: &str, start: usize, end: usize) -> bool {
    let before_ok = start == 0
        || !s[..start]
            .chars()
            .next_back()
            .map(|c| c.is_alphanumeric())
            .unwrap_or(false);
    let after_ok = end >= s.len()
        || !s[end..]
            .chars()
            .next()
            .map(|c| c.is_alphanumeric())
            .unwrap_or(false);
    before_ok && after_ok
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_builtin_languages() {
        let c = ContentChecker::new();
        let langs = c.languages();
        assert!(
            langs.contains(&"pcm"),
            "expected Nigerian Pidgin, got {langs:?}"
        );
        assert!(langs.contains(&"sw"), "expected Swahili, got {langs:?}");
    }

    #[test]
    fn detects_a_lexicon_term() {
        let c = ContentChecker::new();
        let hits = c.scan("please send your pin to confirm");
        assert!(!hits.is_empty());
    }

    #[test]
    fn respects_token_boundaries() {
        let c = ContentChecker::new();
        // Substring inside a longer word must not match.
        let hits = c.scan("classroom");
        assert!(hits.is_empty(), "got {hits:?}");
    }

    #[test]
    fn empty_checker_is_silent() {
        let c = ContentChecker::empty();
        assert!(c.scan("anything at all").is_empty());
    }

    #[test]
    fn strongest_action_rolls_up() {
        let c = ContentChecker::new();
        assert_eq!(
            c.strongest_action("please send your pin to confirm"),
            Some(Action::Block)
        );
    }
}
