//! Synthetic dataset generation for Sheeled.
//!
//! There is no downloadable corpus tagged for African PII, so Sheeled builds
//! its own — from the formats and checksums it already implements. One
//! generator serves two purposes:
//!
//! 1. **Training data** — BIO-tagged sentences in the scheme
//!    `sheeled_ner::onnx::OnnxNer` consumes, for fine-tuning a model.
//! 2. **Regression corpus** — labelled sentences to run the rules engine over,
//!    as a fuzzer that also checks for over-firing.
//!
//! Both are *deterministic*: the same seed and count produce byte-identical
//! output, so a dataset can be regenerated and diffed.
//!
//! ## Honest limits
//!
//! Synthetic data teaches a model the *generator's* distribution, not the
//! world's. A model trained only on this will look great on its own test split
//! and be mediocre in production. Use it as one input: mix in real text
//! (MasakhaNER and your own traffic), and **hold out a hand-labelled test set**
//! — never evaluate on synthetic data.

pub mod anchors;
pub mod bio;
pub mod entities;
pub mod generate;
pub mod regression;
pub mod rng;
pub mod templates;

pub use bio::{tag, LabelledSpan, TaggedSentence, TaggedToken};
pub use bio::{tag_with_spans, SentenceMeta, SpanAnnotation, SpanSentence};
pub use entities::GENERATED_ENTITIES;
pub use generate::{generate, Generated};
pub use regression::{verify, CaseResult, RegressionCase};
pub use rng::Rng;
pub use templates::render_for_entity;

use bio::{find_all, LabelledSpan as SpanLbl};

/// Build a tokenizer-agnostic training set of `count` sentences.
///
/// Each sentence carries its raw text and character-span entities, plus
/// provenance (country, language, negative flag). This is the format the
/// training script consumes: it aligns the spans to a real tokenizer, so the
/// labels do not depend on a particular whitespace split.
///
/// This is preferred over [`build_bio_dataset`] for anything that will actually
/// train a model; the BIO variant is kept for quick inspection and tests.
pub fn build_span_dataset(count: usize, seed: u64) -> Vec<SpanSentence> {
    let mut rng = Rng::new(seed);
    // Only entities a model can actually separate by value. Context-only
    // entities (no value pattern) would only add noise; see
    // `entities::untrainable`.
    let ents = entities::trainable_entities();
    let mut out = Vec::with_capacity(count);

    for i in 0..count {
        let entity = ents[i % ents.len()];
        let g = generate::generate(entity, &mut rng);
        let country = entities::country_of(entity);
        let is_bare = g.text.chars().all(|c| c.is_ascii_digit());

        if is_bare && rng.chance(1, 5) {
            // A hard negative: a bare value with no anchoring context. Use a
            // decoy that no checksum accepts, so it is genuinely negative.
            let len = g.text.chars().filter(|c| c.is_ascii_digit()).count();
            let decoy = generate::non_colliding_digits(&mut rng, len.max(6), false);
            let (text, lang) = templates::render_negative(&mut rng, &decoy);
            out.push(SpanSentence {
                text,
                annotations: Vec::new(),
                meta: SentenceMeta {
                    country: country.to_string(),
                    language: lang.to_string(),
                    negative: true,
                },
            });
        } else if rng.chance(1, 4) {
            // A two-entity sentence, so the model learns that a prompt can hold
            // more than one identifier. Without these it over-labels a second
            // value as the first entity it saw.
            let other = ents[(i / ents.len() + 1) % ents.len()];
            let g2 = generate::generate(other, &mut rng);
            // If the two values collided (same text), the overlap makes
            // annotation ambiguous; fall back to a single-entity sentence.
            if g2.text == g.text {
                let (text, lang, placed) =
                    templates::render_for_entity(&mut rng, entity, &g.text, true);
                let spans = find_all(&text, &placed)
                    .into_iter()
                    .map(|r| SpanLbl::new(entity, r.start, r.end))
                    .collect::<Vec<_>>();
                let mut sent = tag_with_spans(&text, &spans);
                sent.meta = SentenceMeta {
                    country: country.to_string(),
                    language: lang.to_string(),
                    negative: false,
                };
                out.push(sent);
                continue;
            }
            let (text, lang) = templates::render_pair(
                &mut rng,
                templates::noun(entity),
                &g.text,
                templates::noun(other),
                &g2.text,
            );
            // Annotate both values where they actually landed in the text.
            let mut spans = find_all(&text, &g.text)
                .into_iter()
                .map(|r| SpanLbl::new(entity, r.start, r.end))
                .collect::<Vec<_>>();
            spans.extend(
                find_all(&text, &g2.text)
                    .into_iter()
                    .map(|r| SpanLbl::new(other, r.start, r.end)),
            );
            let mut sent = tag_with_spans(&text, &spans);
            sent.meta = SentenceMeta {
                // A pair may span two countries; record the primary's.
                country: country.to_string(),
                language: lang.to_string(),
                negative: false,
            };
            out.push(sent);
        } else {
            let (text, lang, placed) =
                templates::render_for_entity(&mut rng, entity, &g.text, true);
            let spans = find_all(&text, &placed)
                .into_iter()
                .map(|r| SpanLbl::new(entity, r.start, r.end))
                .collect::<Vec<_>>();
            let mut sent = tag_with_spans(&text, &spans);
            sent.meta = SentenceMeta {
                country: country.to_string(),
                language: lang.to_string(),
                negative: false,
            };
            out.push(sent);
        }
    }
    out
}

/// Serialize a span dataset as JSON Lines.
pub fn span_to_jsonl(sentences: &[SpanSentence]) -> String {
    let mut s = String::new();
    for sent in sentences {
        s.push_str(&serde_json::to_string(&sent.to_json()).expect("serializable"));
        s.push('\n');
    }
    s
}

/// Build a BIO-tagged training set of `count` sentences.
///
/// Each sentence embeds one generated value in a language-appropriate carrier
/// and is tagged. About one in five sentences is a *negative* — a bare value
/// with no anchoring context, tagged all-`O` — so the model learns that a
/// digit run alone is not an entity.
pub fn build_bio_dataset(count: usize, seed: u64) -> Vec<TaggedSentence> {
    let mut rng = Rng::new(seed);
    let ents = generate::all_entities();
    let mut out = Vec::with_capacity(count);

    for i in 0..count {
        let entity = ents[i % ents.len()];
        let g = generate::generate(entity, &mut rng);
        let is_bare = g.text.chars().all(|c| c.is_ascii_digit());

        if is_bare && rng.chance(1, 5) {
            // Negative: no context, so no entity.
            let (text, _lang) = templates::render_negative(&mut rng, &g.text);
            out.push(tag(&text, &[]));
        } else {
            let (text, _lang, placed) =
                templates::render_for_entity(&mut rng, entity, &g.text, false);
            let spans = find_all(&text, &placed)
                .into_iter()
                .map(|r| SpanLbl::new(entity, r.start, r.end))
                .collect::<Vec<_>>();
            out.push(tag(&text, &spans));
        }
    }
    out
}

/// Serialize a BIO dataset as JSON Lines (one sentence per line).
pub fn bio_to_jsonl(sentences: &[TaggedSentence]) -> String {
    let mut s = String::new();
    for sent in sentences {
        s.push_str(&serde_json::to_string(&sent.to_json()).expect("serializable"));
        s.push('\n');
    }
    s
}

/// Serialize a regression corpus as JSON.
pub fn regression_to_json(cases: &[RegressionCase]) -> String {
    serde_json::to_string_pretty(cases).expect("serializable")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bio_dataset_has_the_requested_size() {
        assert_eq!(build_bio_dataset(100, 1).len(), 100);
    }

    #[test]
    fn bio_dataset_is_deterministic() {
        assert_eq!(build_bio_dataset(50, 9), build_bio_dataset(50, 9));
    }

    #[test]
    fn bio_dataset_has_positives_and_negatives() {
        let ds = build_bio_dataset(200, 2);
        assert!(ds.iter().any(|s| !s.entities().is_empty()), "no entities");
        assert!(ds.iter().any(|s| s.entities().is_empty()), "no negatives");
    }

    #[test]
    fn every_tagged_entity_is_begin_then_continue() {
        // An I- tag must be preceded by B- or I- of the same label.
        for sent in build_bio_dataset(200, 3) {
            let mut prev: Option<String> = None;
            for tok in &sent.tokens {
                if let Some(rest) = tok.tag.strip_prefix("I-") {
                    let prev_label = prev.as_deref().unwrap_or("");
                    assert_eq!(
                        prev_label,
                        rest,
                        "I-{rest} without a matching B-/I- before it in {:?}",
                        sent.text()
                    );
                }
                prev = tok.label().map(str::to_string);
            }
        }
    }

    #[test]
    fn jsonl_has_one_line_per_sentence() {
        let ds = build_bio_dataset(10, 4);
        let jsonl = bio_to_jsonl(&ds);
        assert_eq!(jsonl.lines().count(), 10);
        for line in jsonl.lines() {
            // Each line is valid JSON.
            let _: serde_json::Value = serde_json::from_str(line).unwrap();
        }
    }

    #[test]
    fn regression_json_round_trips() {
        let cases = regression::build(10, 5);
        let json = regression_to_json(&cases);
        let back: Vec<RegressionCase> = serde_json::from_str(&json).unwrap();
        assert_eq!(back.len(), 10);
    }

    #[test]
    fn span_dataset_excludes_untrainable_entities() {
        // AfriGo has no value pattern, so it must never appear as a training
        // label — it would teach the model to guess.
        for sent in build_span_dataset(3000, 11) {
            for a in &sent.annotations {
                assert_ne!(a.label, "NG_AFRIGO_CARD", "untrainable label in dataset");
            }
        }
    }

    #[test]
    fn span_dataset_contains_multi_entity_sentences() {
        let ds = build_span_dataset(400, 12);
        let multi = ds.iter().filter(|s| s.annotations.len() > 1).count();
        assert!(multi > 0, "no multi-entity sentences were generated");
    }

    #[test]
    fn every_annotation_points_at_its_value() {
        for sent in build_span_dataset(500, 13) {
            for a in &sent.annotations {
                assert!(a.start < a.end, "empty span: {a:?}");
                assert!(a.end <= sent.text.len(), "span past end: {a:?}");
                // The annotated slice must be non-empty and not whitespace.
                let slice = &sent.text[a.start..a.end];
                assert!(!slice.trim().is_empty(), "blank slice at {a:?}");
            }
        }
    }

    #[test]
    fn span_dataset_is_deterministic() {
        assert_eq!(build_span_dataset(80, 14), build_span_dataset(80, 14));
    }
}
