//! Named-entity recognition for African names and places.
//!
//! This crate is the one place in Sheeled where the honest answer to "does a
//! good model exist?" is "not really". African-language NER is under-served,
//! and a model trained mostly on western text misfires on African names — which
//! is exactly the gap Sheeled exists to close.
//!
//! The design is therefore layered, strongest and most portable first:
//!
//! 1. [`NerBackend`] — the trait any backend implements.
//! 2. [`NullNer`] — the default. Detects nothing, so builds without a model
//!    behave exactly like a rules-only build.
//! 3. [`GazetteerNer`] — a dictionary/pattern recogniser for African given
//!    names, surnames, places and languages. It works offline, is auditable,
//!    and has no model weight to ship. It is deliberately conservative: a
//!    gazetteer hit is *supporting* evidence, not proof.
//! 4. `onnx` (feature) — an ONNX token-classification backend for deployments
//!    that want to ship a model. Off by default because it pulls a large,
//!    platform-specific native dependency.

use sheeled_core::{EntityKind, Span};

pub mod content;
pub mod gazetteer;
pub mod lexicon;
#[cfg(feature = "onnx")]
pub mod onnx;

pub use content::{Action, Category, ContentChecker, ContentHit, Severity};
pub use gazetteer::GazetteerNer;
pub use lexicon::{builtin_lexicons, LanguageLexicon, LexiconTerm};

/// A tag produced by an NER backend.
#[derive(Clone, Debug, PartialEq)]
pub struct NerTag {
    /// The entity the model believes this span is.
    pub entity: EntityKind,
    /// Byte range in the input.
    pub span: Span,
    /// Model confidence in `0.0..=1.0`.
    pub score: f32,
    /// A human-readable label, e.g. "PERSON" or "LOC".
    pub label: String,
}

/// Anything that can tag named entities in text.
///
/// Backends must not decide whether a tag becomes a finding; they return
/// scored evidence, and the resolver weighs it in the usual way.
pub trait NerBackend: Send + Sync {
    /// A stable name used in evidence, e.g. "gazetteer" or "xlm-r".
    fn name(&self) -> &'static str;
    /// True if this backend is a curated dictionary rather than a statistical
    /// model.
    ///
    /// The distinction matters downstream: a dictionary hit is recorded as
    /// [`sheeled_core::Evidence::DictionaryHit`] and is not subject to the
    /// model-confidence threshold, because "this word is in the name list" is a
    /// different kind of claim from "the model scored this 0.9".
    fn is_dictionary(&self) -> bool {
        false
    }
    /// Tag the input. Implementations may return an empty vector.
    fn tag(&self, input: &str) -> Vec<NerTag>;
}

/// A backend that finds nothing. Used so that a build with no model still
/// satisfies the pipeline, and so tests can be explicit about "no NER".
pub struct NullNer;

impl NerBackend for NullNer {
    fn name(&self) -> &'static str {
        "null"
    }

    fn tag(&self, _input: &str) -> Vec<NerTag> {
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn null_ner_is_silent() {
        assert!(NullNer.tag("Adebayo Okafor lives in Ibadan").is_empty());
    }
}
