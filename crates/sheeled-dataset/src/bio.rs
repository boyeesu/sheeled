//! Convert a sentence plus entity spans into BIO-tagged tokens.
//!
//! The output is the tagging scheme [`sheeled_ner::onnx::OnnxNer`] consumes:
//! whitespace tokens, each labelled `O` or `B-`/`I-<LABEL>`. Labels are the
//! entity's [`EntityKind::label`] (e.g. `NG_NIN`), so a trained model's
//! `id2label` lines up with the labels the engine already uses.

use sheeled_core::EntityKind;
use std::ops::Range;

/// One labelled token.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TaggedToken {
    pub text: String,
    /// `O`, or `B-<LABEL>` / `I-<LABEL>`.
    pub tag: String,
}

impl TaggedToken {
    /// True if the token starts an entity.
    pub fn is_begin(&self) -> bool {
        self.tag.starts_with("B-")
    }

    /// The entity label without the BIO prefix, or `None` for `O`.
    pub fn label(&self) -> Option<&str> {
        self.tag
            .strip_prefix("B-")
            .or_else(|| self.tag.strip_prefix("I-"))
    }
}

/// A labelled sentence.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TaggedSentence {
    pub tokens: Vec<TaggedToken>,
}

impl TaggedSentence {
    /// Reconstruct the sentence text from its tokens (single spaces).
    pub fn text(&self) -> String {
        self.tokens
            .iter()
            .map(|t| t.text.as_str())
            .collect::<Vec<_>>()
            .join(" ")
    }

    /// The entities present, as labels, in order.
    pub fn entities(&self) -> Vec<String> {
        self.tokens
            .iter()
            .filter(|t| t.is_begin())
            .filter_map(|t| t.label().map(str::to_string))
            .collect()
    }

    /// Serialize as JSON lines (one object per sentence).
    pub fn to_json(&self) -> serde_json::Value {
        serde_json::json!({
            "text": self.text(),
            "tokens": self.tokens.iter().map(|t| t.text.clone()).collect::<Vec<_>>(),
            "tags": self.tokens.iter().map(|t| t.tag.clone()).collect::<Vec<_>>(),
        })
    }
}

/// One entity occurrence in a sentence, as a character span.
///
/// This is the tokenizer-agnostic form: the training script aligns these spans
/// to whatever tokenizer the model uses, so the labels never depend on a
/// particular whitespace split. Emitting spans (rather than pre-tagged tokens)
/// is what avoids the punctuation-attachment bugs a naive whitespace tagger
/// produces — `"5731558578."` must not teach the model that the period is part
/// of the number.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpanAnnotation {
    pub label: String,
    /// Byte offset into the sentence's `text`.
    pub start: usize,
    /// Byte offset (exclusive) into the sentence's `text`.
    pub end: usize,
}

/// A sentence with its raw text and character-span entities.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpanSentence {
    pub text: String,
    pub annotations: Vec<SpanAnnotation>,
    /// Provenance, so a dataset can be regenerated, filtered and audited.
    pub meta: SentenceMeta,
}

/// Where a sentence came from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SentenceMeta {
    /// ISO 3166-1 alpha-2 code of the entity's jurisdiction, or "" if none.
    pub country: String,
    /// Language the carrier template is written in (`en`, `pcm`, `sw`, `ha`).
    pub language: String,
    /// True if this is a negative example (no entities).
    pub negative: bool,
}

impl SpanSentence {
    /// Serialize as one JSON object (a line of JSONL).
    pub fn to_json(&self) -> serde_json::Value {
        serde_json::json!({
            "text": self.text,
            "annotations": self.annotations.iter().map(|a| serde_json::json!({
                "label": a.label,
                "start": a.start,
                "end": a.end,
            })).collect::<Vec<_>>(),
            "meta": {
                "country": self.meta.country,
                "language": self.meta.language,
                "negative": self.meta.negative,
                "synthetic": true,
            },
        })
    }
}

/// Tag `text` and also return the raw spans, for tokenizer-agnostic training.
///
/// Identical matching to [`tag`], but keeps the byte offsets so a downstream
/// tokenizer can decide where token boundaries fall.
pub fn tag_with_spans(text: &str, spans: &[LabelledSpan]) -> SpanSentence {
    let annotations = spans
        .iter()
        .map(|s| SpanAnnotation {
            label: s.entity.label().to_string(),
            start: s.range.start,
            end: s.range.end,
        })
        .collect();
    SpanSentence {
        text: text.to_string(),
        annotations,
        // Filled in by the caller, which knows the generation context.
        meta: SentenceMeta {
            country: String::new(),
            language: String::new(),
            negative: false,
        },
    }
}

/// A span labelled with an entity.
#[derive(Clone, Debug)]
pub struct LabelledSpan {
    pub entity: EntityKind,
    pub range: Range<usize>,
}

impl LabelledSpan {
    pub fn new(entity: EntityKind, start: usize, end: usize) -> Self {
        Self {
            entity,
            range: start..end,
        }
    }
}

/// Tag `text` given a set of labelled character spans.
///
/// Spans are matched against whitespace-delimited tokens by byte offset. A
/// token fully inside a span is tagged `I-<LABEL>` after the first token of
/// that span, which is `B-<LABEL>`. Overlapping spans are not expected; if two
/// bracket the same token, the first listed wins, deterministically.
pub fn tag(text: &str, spans: &[LabelledSpan]) -> TaggedSentence {
    // (token text, byte start, byte end)
    let mut tokens: Vec<(String, usize, usize)> = Vec::new();
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        // Skip whitespace.
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() {
            break;
        }
        let start = i;
        while i < bytes.len() && !bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        tokens.push((text[start..i].to_string(), start, i));
    }

    let mut out = Vec::with_capacity(tokens.len());
    // The index of the span the previous token belonged to, so a second token
    // in the same span becomes `I-` rather than a fresh `B-`.
    let mut prev_span: Option<usize> = None;
    for (tok, ts, te) in tokens {
        // Which span (if any) covers this token?
        let mut assigned: Option<usize> = None;
        for (idx, s) in spans.iter().enumerate() {
            // A token belongs to a span if it starts within it, or is contained
            // by it. Using the token's start keeps a multi-token entity on one
            // consistent span even if punctuation shifts the boundary.
            if (ts >= s.range.start && ts < s.range.end)
                || (ts < s.range.start && te > s.range.start && te <= s.range.end)
            {
                assigned = Some(idx);
                break;
            }
        }
        let tag = match assigned {
            Some(idx) => {
                let label = spans[idx].entity.label();
                if prev_span == Some(idx) {
                    format!("I-{label}")
                } else {
                    format!("B-{label}")
                }
            }
            None => "O".to_string(),
        };
        prev_span = assigned;
        out.push(TaggedToken { text: tok, tag });
    }

    TaggedSentence { tokens: out }
}

/// Find where `needle` occurs in `haystack`, as byte ranges.
pub fn find_all(haystack: &str, needle: &str) -> Vec<Range<usize>> {
    let mut out = Vec::new();
    if needle.is_empty() {
        return out;
    }
    let mut from = 0;
    while let Some(pos) = haystack[from..].find(needle) {
        let start = from + pos;
        let end = start + needle.len();
        out.push(start..end);
        from = end;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tags_a_single_entity() {
        let text = "Customer NIN 13478900989 on file.";
        let start = text.find("13478900989").unwrap();
        let spans = [LabelledSpan::new(EntityKind::NgNin, start, start + 11)];
        let s = tag(text, &spans);
        assert_eq!(s.tokens.len(), 5);
        assert_eq!(s.tokens[0].tag, "O");
        assert_eq!(s.tokens[2].tag, "B-NG_NIN");
        assert_eq!(s.entities(), vec!["NG_NIN"]);
    }

    #[test]
    fn multi_token_entity_gets_i_tags() {
        // Force an entity spanning two tokens.
        let text = "Pay to Ada Lovelace now";
        let start = text.find("Ada").unwrap();
        let end = text.find(" now").unwrap();
        let spans = [LabelledSpan::new(EntityKind::EmailAddress, start, end)];
        let s = tag(text, &spans);
        assert_eq!(s.tokens[2].tag, "B-EMAIL_ADDRESS");
        assert_eq!(s.tokens[3].tag, "I-EMAIL_ADDRESS");
        assert_eq!(s.entities(), vec!["EMAIL_ADDRESS"]);
    }

    #[test]
    fn round_trips_text() {
        let text = "Customer NIN 13478900989 on file.";
        let start = text.find("13478900989").unwrap();
        let spans = [LabelledSpan::new(EntityKind::NgNin, start, start + 11)];
        assert_eq!(tag(text, &spans).text(), text);
    }

    #[test]
    fn no_spans_is_all_o() {
        let s = tag("nothing here", &[]);
        assert!(s.tokens.iter().all(|t| t.tag == "O"));
        assert!(s.entities().is_empty());
    }

    #[test]
    fn find_all_returns_every_occurrence() {
        let hs = "X 12 and 12 and X";
        let hits = find_all(hs, "12");
        assert_eq!(hits.len(), 2);
        assert_eq!(&hs[hits[0].clone()], "12");
        assert_eq!(&hs[hits[1].clone()], "12");
    }

    #[test]
    fn json_has_parallel_arrays() {
        let text = "NIN 13478900989";
        let start = text.find("13478900989").unwrap();
        let spans = [LabelledSpan::new(EntityKind::NgNin, start, start + 11)];
        let v = tag(text, &spans).to_json();
        assert_eq!(v["tokens"].as_array().unwrap().len(), 2);
        assert_eq!(v["tags"].as_array().unwrap().len(), 2);
    }
}
