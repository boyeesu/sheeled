//! Person-name candidate detection.
//!
//! There is no finite list of names, so this detector does not try to *decide*
//! that a span is a name. It emits a [`Candidate`] for every plausible
//! capitalized name run and leaves the decision to the resolver, which requires
//! supporting evidence (a gazetteer hit or an NER model score). That keeps a
//! build with no model silent: with no support the candidate is dropped.
//!
//! The heuristic is deliberately narrow. A run is a candidate only when every
//! token is name-shaped and none is a common capitalized word (a month, a
//! weekday, a title, a document word like "Name" or "Address"). Widening it
//! costs little precision here — support is still required — but it costs time,
//! because every candidate is carried through the rest of the pipeline.

use crate::tokenize::{is_name_run, name_runs};
use sheeled_core::{Candidate, Detector, EntityKind, Evidence, Span};

/// Emits `PERSON` candidates for capitalized name runs.
pub struct PersonDetector;

impl Detector for PersonDetector {
    fn name(&self) -> &'static str {
        "person_name"
    }

    fn entities(&self) -> &[EntityKind] {
        const E: &[EntityKind] = &[EntityKind::Person];
        E
    }

    fn scan(&self, input: &str) -> Vec<Candidate> {
        name_runs(input)
            .into_iter()
            .filter(|run| is_name_run(&input[run.start..run.end]))
            .map(|run| {
                let span = Span::new(run.start, run.end);
                Candidate::new(EntityKind::Person, span, &input[run.start..run.end]).with_evidence(
                    Evidence::FormatMatch {
                        pattern_id: "person_name".to_string(),
                    },
                )
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn raws(input: &str) -> Vec<String> {
        PersonDetector
            .scan(input)
            .into_iter()
            .map(|c| c.raw)
            .collect()
    }

    #[test]
    fn finds_a_two_token_name() {
        assert_eq!(
            raws("Chidinma Nwachukwu filed the report."),
            ["Chidinma Nwachukwu"]
        );
    }

    #[test]
    fn finds_a_hyphenated_and_apostrophe_name() {
        assert_eq!(
            raws("Ngozi O'Brien-Adeyemi arrived."),
            ["Ngozi O'Brien-Adeyemi"]
        );
    }

    #[test]
    fn ignores_months_days_and_document_words() {
        // None of these is a name; they must not become candidates.
        assert!(raws("January Monday Name Address Street").is_empty());
    }

    #[test]
    fn caps_each_run_at_three_tokens() {
        // Longer capitalized stretches are split rather than treated as one name.
        let rs = raws("One Two Three Four Five Six");
        assert!(!rs.is_empty());
        assert!(
            rs.iter().all(|r| r.split_whitespace().count() <= 3),
            "got {rs:?}"
        );
    }

    #[test]
    fn ignores_lowercase_text() {
        assert!(raws("the quick brown fox").is_empty());
    }

    #[test]
    fn finds_a_name_inside_a_sentence() {
        assert_eq!(raws("please call Amina Bello today"), ["Amina Bello"]);
    }
}
