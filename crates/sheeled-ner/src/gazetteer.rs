//! A dictionary-based recogniser for African names, places and languages.
//!
//! This exists because a general NER model trained on western text handles
//! African names poorly: it will tag "John Smith" and miss "Chidinma
//! Nwachukwu", or mislabel "Ibadan" as an organisation. A curated gazetteer is
//! small, fast, auditable and offline, and it is easy for contributors to
//! extend one language at a time.
//!
//! It is deliberately *conservative*. A gazetteer hit is supporting evidence
//! that raises confidence, never proof on its own, because many African names
//! are also common words in other contexts.

use crate::{NerBackend, NerTag};
use sheeled_core::{EntityKind, Span};
use std::collections::HashSet;

/// What a gazetteer entry denotes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EntryKind {
    GivenName,
    Surname,
    Place,
    Language,
}

impl EntryKind {
    fn entity(&self) -> EntityKind {
        // The gazetteer recognises unstructured personal data, so each kind
        // maps to the matching unstructured entity. This field is advisory:
        // for a *dictionary* backend the engine decides support from the
        // `label` (see `tag_supports`), precisely because a language mention is
        // not a person or an address. `Language` carries `Address` only so the
        // field is populated, and its `LANGUAGE` label supports nothing.
        match self {
            EntryKind::GivenName | EntryKind::Surname => EntityKind::Person,
            EntryKind::Place | EntryKind::Language => EntityKind::Address,
        }
    }

    fn label(&self) -> &'static str {
        match self {
            EntryKind::GivenName => "GIVEN_NAME",
            EntryKind::Surname => "SURNAME",
            EntryKind::Place => "PLACE",
            EntryKind::Language => "LANGUAGE",
        }
    }
}

/// A curated gazetteer, keyed by lower-cased token.
pub struct GazetteerNer {
    given_names: HashSet<String>,
    surnames: HashSet<String>,
    places: HashSet<String>,
    languages: HashSet<String>,
    /// Minimum token length to consider, to avoid short false hits.
    min_len: usize,
}

impl Default for GazetteerNer {
    fn default() -> Self {
        Self::new()
    }
}

impl GazetteerNer {
    /// A gazetteer loaded with a conservative starter set of common African
    /// given names, surnames and major places drawn from the tier-1 countries.
    pub fn new() -> Self {
        let set = |words: &[&str]| -> HashSet<String> {
            words.iter().map(|w| w.to_lowercase()).collect()
        };
        Self {
            given_names: set(GIVEN_NAMES),
            surnames: set(SURNAMES),
            places: set(PLACES),
            languages: set(LANGUAGES),
            min_len: 4,
        }
    }

    /// Add extra given names, for example from a deployment's own list.
    pub fn extend_given_names<I, S>(&mut self, words: I)
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        for w in words {
            self.given_names.insert(w.as_ref().to_lowercase());
        }
    }

    /// Total number of entries across all categories.
    pub fn len(&self) -> usize {
        self.given_names.len() + self.surnames.len() + self.places.len() + self.languages.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    fn classify(&self, lower: &str) -> Option<EntryKind> {
        if self.given_names.contains(lower) {
            Some(EntryKind::GivenName)
        } else if self.surnames.contains(lower) {
            Some(EntryKind::Surname)
        } else if self.places.contains(lower) {
            Some(EntryKind::Place)
        } else if self.languages.contains(lower) {
            Some(EntryKind::Language)
        } else {
            None
        }
    }
}

impl NerBackend for GazetteerNer {
    fn name(&self) -> &'static str {
        "gazetteer"
    }

    fn is_dictionary(&self) -> bool {
        true
    }

    fn tag(&self, input: &str) -> Vec<NerTag> {
        let mut tags = Vec::new();
        let mut start = None;
        for (i, ch) in input.char_indices() {
            let is_word = ch.is_alphabetic() || ch == '-';
            match (is_word, start) {
                (true, None) => start = Some(i),
                (false, Some(s)) => {
                    push_tag(input, s, i, self, &mut tags);
                    start = None;
                }
                _ => {}
            }
        }
        if let Some(s) = start {
            push_tag(input, s, input.len(), self, &mut tags);
        }
        tags
    }
}

fn push_tag(input: &str, start: usize, end: usize, ner: &GazetteerNer, out: &mut Vec<NerTag>) {
    let token = &input[start..end];
    if token.len() < ner.min_len {
        return;
    }
    let lower = token.to_lowercase();
    if let Some(kind) = ner.classify(&lower) {
        out.push(NerTag {
            entity: kind.entity(),
            span: Span::new(start, end),
            // A single gazetteer hit is weak-to-moderate evidence.
            score: 0.6,
            label: kind.label().to_string(),
        });
    }
}

/// Given names across the tier-1 countries. A conservative starter set drawn
/// from common Nigerian, Kenyan, South African, Ghanaian and Egyptian names.
/// Real deployments extend this per country and per language.
pub const GIVEN_NAMES: &[&str] = &[
    // Nigeria
    "Adebayo",
    "Chidinma",
    "Chukwuemeka",
    "Ngozi",
    "Emeka",
    "Aisha",
    "Fatima",
    "Oluwaseun",
    "Tunde",
    "Yemi",
    "Ifeoma",
    "Nneka",
    "Abubakar",
    "Chioma",
    "Obinna",
    "Folake",
    "Bolanle",
    "Kelechi",
    "Amara",
    "Sade",
    // Kenya
    "Wanjiku",
    "Achieng",
    "Chebet",
    "Nyambura",
    // South Africa
    "Thabo",
    "Nomsa",
    "Sipho",
    "Lerato",
    "Mandla",
    "Zanele",
    "Bongani",
    "Nomvula",
    "Pieter",
    "Johan",
    "Anele",
    // Ghana
    "Kwame",
    "Akosua",
    "Kofi",
    "Abena",
    "Yaw",
    "Adwoa",
    // Egypt / Arabic
    "Ahmed",
    "Mona",
    "Khaled",
    "Hossam",
    "Yasmin",
    "Mostafa",
    "Farida",
    "Salah",
    "Hassan",
    "Nour",
];

/// Surnames across the tier-1 countries.
pub const SURNAMES: &[&str] = &[
    // Nigeria
    "Okafor",
    "Adeyemi",
    "Nwachukwu",
    "Balogun",
    "Okonkwo",
    "Bello",
    "Eze",
    "Ogunleye",
    "Adeleke",
    "Ibrahim",
    "Mohammed",
    "Ogundipe",
    "Amadi",
    // Kenya
    "Otieno",
    "Kamau",
    "Njoroge",
    "Mwangi",
    "Wekesa",
    "Omondi",
    "Wafula",
    "Kipchoge",
    // South Africa
    "Dlamini",
    "Nkosi",
    "Mokoena",
    "Botha",
    "Ndlovu",
    "Khumalo",
    "Van Der Merwe",
    // Ghana
    "Mensah",
    "Boateng",
    "Owusu",
    "Asante",
    "Agyeman",
    "Osei",
];

/// Major places in the tier-1 countries.
pub const PLACES: &[&str] = &[
    // Nigeria
    "Lagos",
    "Abuja",
    "Ibadan",
    "Kano",
    "Enugu",
    "Benin City",
    // Kenya
    "Nairobi",
    "Mombasa",
    "Kisumu",
    "Nakuru",
    // South Africa
    "Johannesburg",
    "Pretoria",
    "Durban",
    "Soweto",
    "Gqeberha",
    // Ghana
    "Accra",
    "Kumasi",
    "Tamale",
    "Takoradi",
    // Egypt
    "Cairo",
    "Alexandria",
    "Giza",
    "Luxor",
    "Aswan",
];

/// Languages, surfaced so a deployment can see code-switching.
pub const LANGUAGES: &[&str] = &[
    "Yoruba",
    "Igbo",
    "Hausa",
    "Swahili",
    "Zulu",
    "Xhosa",
    "Afrikaans",
    "Twi",
    "Amharic",
    "Arabic",
    "Pidgin",
    "Somali",
    "Oromo",
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_a_nigerian_name() {
        let n = GazetteerNer::new();
        let tags = n.tag("Chidinma Nwachukwu filed the report.");
        let labels: Vec<_> = tags.iter().map(|t| t.label.clone()).collect();
        assert!(labels.contains(&"GIVEN_NAME".to_string()), "got {labels:?}");
        assert!(labels.contains(&"SURNAME".to_string()), "got {labels:?}");
    }

    #[test]
    fn detects_a_place() {
        let n = GazetteerNer::new();
        let tags = n.tag("She lives in Ibadan now.");
        assert!(tags.iter().any(|t| t.label == "PLACE"));
    }

    #[test]
    fn ignores_short_tokens() {
        let n = GazetteerNer::new();
        // "in", "on" etc. must never match.
        assert!(n.tag("in on at by").is_empty());
    }

    #[test]
    fn has_a_useful_seed_size() {
        assert!(GazetteerNer::new().len() > 100);
    }

    #[test]
    fn extend_adds_given_names() {
        let mut n = GazetteerNer::new();
        n.extend_given_names(["Ngozika", "Adaeze"]);
        assert!(n
            .tag("Adaeze visited.")
            .iter()
            .any(|t| t.label == "GIVEN_NAME"));
    }
}
