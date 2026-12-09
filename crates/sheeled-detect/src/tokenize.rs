//! Lightweight word tokenisation and the stop-list shared by the unstructured
//! PII detectors.
//!
//! This is not a linguistically complete tokeniser and does not try to be. It
//! segments on token characters (letters plus internal apostrophes and hyphens)
//! and keeps byte offsets, which is all the detectors need.

use sheeled_core::Span;

/// Words that are capitalized in ordinary writing but are not names.
///
/// Used to *break* name runs, so "Dr Chidinma Nwachukwu" yields the run
/// "Chidinma Nwachukwu" rather than being discarded wholesale.
pub const STOPWORDS: &[&str] = &[
    // articles, conjunctions, prepositions, pronouns
    "the",
    "a",
    "an",
    "and",
    "but",
    "or",
    "nor",
    "so",
    "yet",
    "for",
    "in",
    "on",
    "at",
    "by",
    "to",
    "of",
    "is",
    "are",
    "was",
    "were",
    "be",
    "been",
    "am",
    "this",
    "that",
    "these",
    "those",
    "my",
    "your",
    "his",
    "her",
    "its",
    "our",
    "their",
    "i",
    "we",
    "you",
    "he",
    "she",
    "it",
    "they",
    // greetings, titles and correspondence
    "mr",
    "mrs",
    "ms",
    "miss",
    "dr",
    "prof",
    "sir",
    "madam",
    "dear",
    "hi",
    "hello",
    "please",
    "thank",
    "thanks",
    "regards",
    "best",
    "kind",
    "yours",
    "sincerely",
    "attn",
    // document/field words that are commonly capitalized
    "name",
    "address",
    "phone",
    "email",
    "date",
    "time",
    "nin",
    "bvn",
    "id",
    "ref",
    "no",
    "number",
    "account",
    "account number",
    "customer",
    "client",
    "patient",
    "applicant",
    "subject",
    "reference",
    "street",
    "road",
    "avenue",
    "close",
    "crescent",
    "drive",
    "way",
    "lane",
    "plot",
    "block",
    "flat",
    "suite",
    "estate",
    "layout",
    "zone",
    "bus",
    "stop",
    "p",
    "o",
    "box",
    // months
    "january",
    "february",
    "march",
    "april",
    "may",
    "june",
    "july",
    "august",
    "september",
    "october",
    "november",
    "december",
    "jan",
    "feb",
    "mar",
    "apr",
    "jun",
    "jul",
    "aug",
    "sep",
    "sept",
    "oct",
    "nov",
    "dec",
    // weekdays
    "monday",
    "tuesday",
    "wednesday",
    "thursday",
    "friday",
    "saturday",
    "sunday",
    "mon",
    "tue",
    "tues",
    "wed",
    "thu",
    "thur",
    "thurs",
    "fri",
    "sat",
    "sun",
    // countries and continents in the target set (a country is not a person)
    "nigeria",
    "kenya",
    "ghana",
    "egypt",
    "rwanda",
    "morocco",
    "senegal",
    "ethiopia",
    "tanzania",
    "uganda",
    "south africa",
    "africa",
    "europe",
    "asia",
    "america",
    "london",
    "usa",
    "uk",
];

/// Short all-caps strings that are almost always acronyms, not names.
pub const ACRONYMS: &[&str] = &[
    "USD", "GBP", "EUR", "NGN", "KES", "ZAR", "GHS", "EGP", "FBI", "CIA", "NGO", "CEO", "CTO",
    "CFO", "GDP", "VAT", "PII", "API", "URL", "HTTP", "HTTPS", "PDF", "CSV", "JSON", "SQL",
];

/// A byte span in the input.
pub type Run = Span;

fn is_token_char(c: char) -> bool {
    c.is_alphabetic() || c == '\'' || c == '\u{2019}' || c == '-'
}

/// True if a bare token looks like a name word: `Titlecase`, allowing internal
/// capitals after an apostrophe or hyphen (`O'Brien`, `Ngozi-Adeyemi`,
/// `McDonald`). ALLCAPS tokens are rejected here and handled (if at all) by a
/// model or the gazetteer.
fn is_name_like(token: &str) -> bool {
    let chars: Vec<char> = token.chars().collect();
    let Some(&first) = chars.first() else {
        return false;
    };
    if !first.is_uppercase() {
        return false;
    }
    let mut after_connector = false;
    for &c in &chars[1..] {
        if c.is_lowercase() {
            after_connector = false;
        } else if c == '\'' || c == '\u{2019}' || c == '-' {
            after_connector = true;
        } else if c.is_uppercase() && after_connector {
            after_connector = false;
        } else {
            return false;
        }
    }
    true
}

fn is_stopword(token: &str) -> bool {
    let lower = token.to_lowercase();
    STOPWORDS.iter().any(|s| *s == lower)
}

/// Find maximal runs of one to three name-like, non-stopword tokens joined by
/// spaces only.
pub fn name_runs(input: &str) -> Vec<Run> {
    let mut tokens: Vec<(usize, usize)> = Vec::new();
    let mut start: Option<usize> = None;
    for (i, ch) in input.char_indices() {
        if is_token_char(ch) {
            if start.is_none() {
                start = Some(i);
            }
        } else if let Some(s) = start.take() {
            tokens.push((s, i));
        }
    }
    if let Some(s) = start {
        tokens.push((s, input.len()));
    }

    let mut runs = Vec::new();
    let mut run_start: Option<usize> = None;
    let mut run_end = 0usize;
    let mut count = 0usize;
    let mut prev_end: Option<usize> = None;

    for (s, e) in tokens {
        let token = &input[s..e];
        let joined = prev_end.map(|pe| input[pe..s].chars().all(|c| c == ' ' || c == '\t'));
        let name_like = is_name_like(token);
        let stop = is_stopword(token);

        let extends =
            name_like && !stop && run_start.is_some() && count < 3 && joined == Some(true);

        if extends {
            run_end = e;
            count += 1;
        } else {
            if count > 0 {
                runs.push(Span::new(run_start.unwrap(), run_end));
            }
            if name_like && !stop {
                run_start = Some(s);
                run_end = e;
                count = 1;
            } else {
                run_start = None;
                count = 0;
            }
        }
        prev_end = Some(e);
    }
    if count > 0 {
        runs.push(Span::new(run_start.unwrap(), run_end));
    }
    runs
}

/// A final guard on a run: reject runs whose every token is a known acronym.
pub fn is_name_run(text: &str) -> bool {
    let tokens: Vec<&str> = text.split_whitespace().collect();
    if tokens.is_empty() || tokens.len() > 3 {
        return false;
    }
    !tokens.iter().all(|t| ACRONYMS.contains(t))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spans(input: &str) -> Vec<&str> {
        name_runs(input)
            .into_iter()
            .map(|r| &input[r.start..r.end])
            .collect()
    }

    #[test]
    fn splits_at_a_title() {
        assert_eq!(spans("Dr Chidinma Nwachukwu"), ["Chidinma Nwachukwu"]);
    }

    #[test]
    fn requires_a_space_join() {
        // A comma is not a name join.
        assert_eq!(spans("Chidinma, Nwachukwu"), ["Chidinma", "Nwachukwu"]);
    }

    #[test]
    fn caps_run_length_at_three() {
        let s = spans("One Two Three Four");
        assert_eq!(s, ["One Two Three", "Four"]);
        assert!(s.iter().all(|r| r.split_whitespace().count() <= 3));
    }

    #[test]
    fn rejects_acronyms() {
        assert!(!is_name_run("USD GBP"));
        assert!(is_name_run("Chidinma Nwachukwu"));
    }
}
