//! Generate a corpus for regression-testing the rules engine.
//!
//! The same generators that produce training data also produce a set of
//! known-entity sentences plus expected entities. Running the engine over it
//! answers a simple, checkable question: *does the detector still find what it
//! found before?* It is a fuzzer's worth of inputs without a fuzzer.

use crate::anchors;
use crate::bio::{find_all, LabelledSpan};
use crate::generate;
use crate::rng::Rng;
use crate::templates;
use serde::{Deserialize, Serialize};
use sheeled_core::{EntityKind, Requirement};

/// One regression case: text, and the entities it should produce.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RegressionCase {
    /// The sentence.
    pub text: String,
    /// Expected entity machine-labels (e.g. "NG_NIN"), order-independent.
    /// Empty for a negative case.
    pub expect_entities: Vec<String>,
    /// True if this is a *negative* case that must produce no findings.
    pub is_negative: bool,
    /// True if the case is inherently ambiguous — several entity kinds can
    /// legitimately claim the same value — so a different-but-plausible label
    /// is not a failure.
    pub ambiguous: bool,
}

/// Build a regression corpus of `count` cases using `seed`.
///
/// Each case is generated from the entity's *declared* scoring rule:
///
/// - an **anchored** entity is placed next to one of its real anchor keywords,
///   so it should fire;
/// - a **format-suffixed** entity stands alone;
/// - a **checksummed** entity is checksum-valid by construction;
/// - about one in five cases is a **negative**: a bare value with no anchor,
///   which must produce nothing.
///
/// Expectations are therefore honest: they reflect what the engine is
/// configured to do, not what a generator author hoped.
pub fn build(count: usize, seed: u64) -> Vec<RegressionCase> {
    let mut rng = Rng::new(seed);
    // The entities that can be placed in a sentence and expected to fire.
    let entities: Vec<EntityKind> = generate::all_entities()
        .into_iter()
        .filter(|&e| anchors::requirement_for(e).is_some())
        .collect();
    let mut cases = Vec::with_capacity(count);

    for i in 0..count {
        let entity = entities[i % entities.len()];
        let g = generate::generate(entity, &mut rng);
        let requirement = anchors::requirement_for(entity);
        let bare = looks_like_a_bare_value(&g.text);
        // A negative is only meaningful for an entity whose bare value could
        // otherwise be mistaken for one — i.e. anchored, digit-shaped entities.
        let want_negative =
            bare && matches!(
                requirement,
                Some(Requirement::Anchor) | Some(Requirement::AnchorUnconfirmed)
            ) && rng.chance(1, 5);

        if want_negative {
            // Use a digit run that no checksum claims, so the negative is
            // genuinely negative rather than a lucky collision.
            let len = g.text.chars().filter(|c| c.is_ascii_digit()).count();
            // No leading zero: a leading zero also makes a run look like a
            // national-format phone number in several packs, which would fire
            // for reasons unrelated to the entity being tested.
            let decoy = generate::non_colliding_digits(&mut rng, len.max(6), false);
            let (text, _lang) = templates::render_negative(&mut rng, &decoy);
            cases.push(RegressionCase {
                text,
                expect_entities: vec![],
                is_negative: true,
                ambiguous: false,
            });
            continue;
        }

        // Choose a carrier: a real anchor keyword if the entity needs one,
        // otherwise the plain noun.
        let keyword_words = anchors::keywords_for(entity);
        let anchor = if matches!(
            requirement,
            Some(Requirement::Anchor) | Some(Requirement::AnchorUnconfirmed)
        ) {
            keyword_words.first().cloned()
        } else {
            None
        };
        // Structured identifiers are placed next to a real anchor keyword (when
        // they need one); unstructured personal data uses its keyword-free
        // carrier instead.
        let (text, _lang, _placed) = match entity {
            EntityKind::Person | EntityKind::Address => {
                templates::render_for_entity(&mut rng, entity, &g.text, false)
            }
            _ => {
                let label_word = anchor.unwrap_or_else(|| templates::noun(entity).to_string());
                templates::render_positive(&mut rng, &label_word, &g.text)
            }
        };

        // Ambiguous shapes: a bare value that several entities share.
        let ambiguous = is_ambiguous_value(&g.text);
        cases.push(RegressionCase {
            text,
            expect_entities: vec![entity.label().to_string()],
            is_negative: false,
            ambiguous,
        });
    }
    cases
}

/// Values whose shape more than one entity shares, so the engine may
/// legitimately report a different (or additional) label.
fn is_ambiguous_value(text: &str) -> bool {
    // A bare digit run is claimed by whichever pack's pattern (and anchor)
    // matches. When Sheeled scans with *all* packs at once, cross-jurisdiction
    // collisions are expected and legitimate: a 10-digit number anchored by
    // "TIN" is both a Nigerian JTB TIN and a South African tax reference. The
    // corpus counts these as ambiguous rather than as failures; per-jurisdiction
    // scanning (`scan_jurisdiction`) is the disambiguating tool.
    let all_digits = text.chars().all(|c| c.is_ascii_digit());
    // Digit runs of the commonly shared lengths, and any long card-like value.
    (all_digits && matches!(text.len(), 8 | 9 | 10 | 11 | 13 | 14)) || text.len() >= 13
}

/// Whether a value is the sort that a negative case can sensibly use.
fn looks_like_a_bare_value(text: &str) -> bool {
    text.chars().all(|c| c.is_ascii_digit())
}

/// A labelled span for the generated value inside `text`, for BIO tagging.
pub fn spans_for(text: &str, value: &str, entity: EntityKind) -> Vec<LabelledSpan> {
    find_all(text, value)
        .into_iter()
        .map(|r| LabelledSpan::new(entity, r.start, r.end))
        .collect()
}

/// The outcome of checking one case against the engine.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CaseResult {
    /// The sentence that was checked.
    pub text: String,
    /// Labels the engine actually reported.
    pub found: Vec<String>,
    /// Labels the case expected.
    pub expected: Vec<String>,
    /// True if the case passed.
    pub ok: bool,
}

/// Run the rules engine over every case and compare with expectations.
///
/// A positive case passes if the engine reports its expected entity *among* the
/// findings (it may legitimately find more — a template containing a value and
/// a phone number could yield both). A negative case passes only if nothing is
/// found. Returns one [`CaseResult`] per case.
pub fn verify(cases: &[RegressionCase]) -> Vec<CaseResult> {
    let engine = sheeled_engine::Engine::new(sheeled_engine::EngineConfig::default());
    cases
        .iter()
        .map(|c| {
            let found: Vec<String> = engine
                .scan(&c.text)
                .into_iter()
                .map(|f| f.entity.label().to_string())
                .collect();
            let ok = if c.is_negative {
                found.is_empty()
            } else if c.ambiguous {
                // The exact label may differ; require only that *something*
                // was found, so the case still guards against silence.
                !found.is_empty()
            } else {
                c.expect_entities.iter().all(|e| found.contains(e))
            };
            CaseResult {
                text: c.text.clone(),
                found,
                expected: c.expect_entities.clone(),
                ok,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_the_requested_count() {
        assert_eq!(build(100, 1).len(), 100);
        assert_eq!(build(0, 1).len(), 0);
    }

    #[test]
    fn is_deterministic() {
        assert_eq!(build(50, 7), build(50, 7));
    }

    #[test]
    fn has_some_negatives_and_some_positives() {
        let cases = build(200, 3);
        assert!(cases.iter().any(|c| c.is_negative), "no negatives");
        assert!(cases.iter().any(|c| !c.is_negative), "no positives");
    }

    #[test]
    fn negatives_have_no_expected_entities() {
        for c in build(200, 4).into_iter().filter(|c| c.is_negative) {
            assert!(c.expect_entities.is_empty());
        }
    }

    #[test]
    fn positives_name_at_least_one_entity() {
        for c in build(200, 5).into_iter().filter(|c| !c.is_negative) {
            assert!(!c.expect_entities.is_empty());
        }
    }

    #[test]
    fn spans_locate_the_value() {
        let text = "Customer NIN 13478900989 on file.";
        let spans = spans_for(text, "13478900989", EntityKind::NgNin);
        assert_eq!(spans.len(), 1);
        assert_eq!(&text[spans[0].range.clone()], "13478900989");
    }

    #[test]
    fn the_engine_passes_the_corpus_across_many_seeds() {
        // This is the crate's reason to exist, expressed as a test: the rules
        // engine must satisfy the corpus the generator builds from its own
        // declared scoring rules, across seeds, not just a lucky one.
        //
        // Kept deliberately small so a debug `cargo test` stays fast — a full
        // scan runs every country pack and the gazetteer, so this is the
        // expensive test in the crate. The CLI
        // (`sheeled dataset verify --count N --seed S`) runs it at scale.
        for seed in 0..4u64 {
            let cases = build(120, seed);
            let results = verify(&cases);
            let failures: Vec<&CaseResult> = results.iter().filter(|r| !r.ok).collect();
            assert!(
                failures.is_empty(),
                "seed {seed}: {} case(s) failed, first: {:?} expected {:?} found {:?}",
                failures.len(),
                failures[0].text,
                failures[0].expected,
                failures[0].found,
            );
        }
    }
}
