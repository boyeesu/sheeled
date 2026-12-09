//! Context anchoring.
//!
//! Because most African identifiers have no checksum, a bare digit string is a
//! weak signal: eleven digits could be a NIN, a BVN, an amount, or a serial.
//! Sheeled treats a nearby keyword ("NIN", "BVN", "account number") as the
//! evidence that disambiguates. This module tokenises the input and annotates
//! each candidate with the distance to the nearest anchor keyword.

use sheeled_core::{Candidate, EntityKind, Evidence};
use std::collections::HashMap;

/// A token with its byte range, so we can measure keyword proximity.
struct Token {
    text: String,
    start: usize,
    end: usize,
}

impl Token {
    /// The token text used for matching. Tokens are already lower-cased by the
    /// tokenizer; this exists so the matching code reads clearly and any future
    /// normalisation (accents, plurals) has one home.
    fn normalized(&self) -> &str {
        &self.text
    }
}

/// Maps entity kinds to the keywords that anchor them.
pub struct ContextAnchors {
    /// Multi-token anchor phrases per entity. A keyword like `"national-id"`
    /// is stored as `["national", "id"]` so it matches `"national ID"`,
    /// `"national-id"` and `"national id"` alike.
    map: HashMap<EntityKind, Vec<Vec<String>>>,
    /// How many tokens away a keyword may be and still count.
    window: u16,
}

impl ContextAnchors {
    pub fn new(window: u16) -> Self {
        Self {
            map: HashMap::new(),
            window,
        }
    }

    /// Register anchor keywords for an entity. Keywords are matched
    /// case-insensitively as whole tokens.
    ///
    /// A keyword may itself be a phrase. Hyphens are treated as token
    /// separators, so `"national-id"` is stored as the phrase `national id`
    /// and matches the same spans as `"national ID"` in the text.
    pub fn add(&mut self, entity: EntityKind, keywords: &[&str]) -> &mut Self {
        let entry = self.map.entry(entity).or_default();
        for k in keywords {
            let phrase: Vec<String> = k
                .split(|c: char| c == '-' || c.is_whitespace())
                .filter(|s| !s.is_empty())
                .map(|s| s.to_lowercase())
                .collect();
            if !phrase.is_empty() {
                entry.push(phrase);
            }
        }
        self
    }

    /// Annotate candidates in place with `ContextKeyword` evidence.
    pub fn annotate(&self, input: &str, cands: &mut [Candidate]) {
        if self.map.is_empty() {
            return;
        }
        let tokens = tokenize(input);

        for cand in cands.iter_mut() {
            let Some(phrases) = self.map.get(&cand.entity) else {
                continue;
            };
            // Find the token index nearest to the candidate span.
            let cand_tok = nearest_token_index(&tokens, cand.span.start);

            let mut best: Option<(String, u16)> = None;
            for phrase in phrases {
                // Every occurrence of this phrase as consecutive tokens.
                for start in 0..=tokens.len().saturating_sub(phrase.len()) {
                    let matches = phrase
                        .iter()
                        .enumerate()
                        .all(|(j, w)| tokens[start + j].normalized() == *w);
                    if !matches {
                        continue;
                    }
                    // Distance is measured to the phrase's nearest token.
                    let phrase_end = start + phrase.len() - 1;
                    let Some(ct) = cand_tok else {
                        continue;
                    };
                    let dist = if ct < start {
                        (start - ct) as u16
                    } else if ct > phrase_end {
                        (ct - phrase_end) as u16
                    } else {
                        0
                    };
                    if dist <= self.window {
                        let better = match &best {
                            Some((_, d)) => dist < *d,
                            None => true,
                        };
                        if better {
                            best = Some((phrase.join("-"), dist));
                        }
                    }
                }
            }

            if let Some((keyword, distance_tokens)) = best {
                cand.evidence.push(Evidence::ContextKeyword {
                    keyword,
                    distance_tokens,
                });
            }
        }
    }
}

fn tokenize(input: &str) -> Vec<Token> {
    let mut tokens = Vec::new();
    let mut start = None;
    for (i, ch) in input.char_indices() {
        // Hyphens are token *separators*, not part of a word: real text writes
        // "national ID" and "national-id" interchangeably, and an anchor must
        // match both. The regex detectors are unaffected; this only affects
        // anchor matching.
        let is_word = ch.is_alphanumeric();
        match (is_word, start) {
            (true, None) => start = Some(i),
            (false, Some(s)) => {
                tokens.push(Token {
                    text: input[s..i].to_lowercase(),
                    start: s,
                    end: i,
                });
                start = None;
            }
            _ => {}
        }
    }
    if let Some(s) = start {
        tokens.push(Token {
            text: input[s..].to_lowercase(),
            start: s,
            end: input.len(),
        });
    }
    tokens
}

/// Index of the token whose range is nearest to (or containing) `pos`.
fn nearest_token_index(tokens: &[Token], pos: usize) -> Option<usize> {
    let mut best: Option<(usize, usize)> = None; // (distance, index)
    for (i, t) in tokens.iter().enumerate() {
        let dist = if pos < t.start {
            t.start - pos
        } else {
            pos.saturating_sub(t.end)
        };
        match best {
            Some((bd, _)) if dist >= bd => {}
            _ => best = Some((dist, i)),
        }
    }
    best.map(|(_, i)| i)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sheeled_core::Span;

    fn cand(entity: EntityKind, span: Span) -> Candidate {
        Candidate::new(entity, span, "x")
    }

    #[test]
    fn annotates_nearby_keyword() {
        let mut a = ContextAnchors::new(5);
        a.add(EntityKind::NgNin, &["NIN"]);
        let text = "the NIN is 13478900989 now";
        let mut cands = vec![cand(EntityKind::NgNin, Span::new(11, 22))];
        a.annotate(text, &mut cands);
        assert!(cands[0].anchor_distance().is_some());
    }

    #[test]
    fn no_annotation_when_far() {
        let mut a = ContextAnchors::new(1);
        a.add(EntityKind::NgNin, &["NIN"]);
        let text = "NIN one two three four five six 13478900989";
        let mut cands = vec![cand(EntityKind::NgNin, Span::new(34, 45))];
        a.annotate(text, &mut cands);
        assert!(cands[0].anchor_distance().is_none());
    }

    #[test]
    fn only_annotates_matching_entity() {
        let mut a = ContextAnchors::new(5);
        a.add(EntityKind::NgBvn, &["BVN"]);
        let text = "the NIN is 13478900989 now";
        let mut cands = vec![cand(EntityKind::NgNin, Span::new(11, 22))];
        a.annotate(text, &mut cands);
        assert!(cands[0].anchor_distance().is_none());
    }

    #[test]
    fn hyphenated_anchor_matches_spaced_text() {
        // The bug this guards against: `national-id` listed as an anchor, but
        // the text says "national ID".
        let mut a = ContextAnchors::new(5);
        a.add(EntityKind::RwNationalId, &["national-id"]);
        let text = "my national ID is 1206183104154672";
        let start = text.find("1206183104154672").unwrap();
        let mut cands = vec![cand(EntityKind::RwNationalId, Span::new(start, text.len()))];
        a.annotate(text, &mut cands);
        assert!(
            cands[0].anchor_distance().is_some(),
            "hyphenated anchor did not match spaced text"
        );
    }

    #[test]
    fn spaced_anchor_matches_hyphenated_text() {
        let mut a = ContextAnchors::new(5);
        a.add(EntityKind::RwNationalId, &["national id"]);
        let text = "my national-id is 1206183104154672";
        let start = text.find("1206183104154672").unwrap();
        let mut cands = vec![cand(EntityKind::RwNationalId, Span::new(start, text.len()))];
        a.annotate(text, &mut cands);
        assert!(cands[0].anchor_distance().is_some());
    }

    #[test]
    fn phrase_does_not_match_partial_adjacency() {
        // "national" and "ID" separated by another word must not match the
        // phrase "national id".
        let mut a = ContextAnchors::new(5);
        a.add(EntityKind::RwNationalId, &["national-id"]);
        let text = "national tax ID 1206183104154672";
        let start = text.find("1206183104154672").unwrap();
        let mut cands = vec![cand(EntityKind::RwNationalId, Span::new(start, text.len()))];
        a.annotate(text, &mut cands);
        assert!(cands[0].anchor_distance().is_none());
    }

    #[test]
    fn single_and_multi_word_anchors_coexist() {
        let mut a = ContextAnchors::new(5);
        a.add(EntityKind::RwNationalId, &["NID", "national-id"]);
        for text in ["NID 1206183104154672", "national id 1206183104154672"] {
            let start = text.find("1206183104154672").unwrap();
            let mut cands = vec![cand(EntityKind::RwNationalId, Span::new(start, text.len()))];
            a.annotate(text, &mut cands);
            assert!(cands[0].anchor_distance().is_some(), "failed on {text:?}");
        }
    }
}
