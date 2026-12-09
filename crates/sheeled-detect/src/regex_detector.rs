use regex::Regex;
use sheeled_core::{Candidate, Detector, EntityKind, Evidence, Span};

/// A single pattern rule: an entity and the regex that finds candidates for it.
pub struct RegexRule {
    pub entity: EntityKind,
    pub pattern_id: &'static str,
    pub regex: Regex,
}

impl RegexRule {
    /// Compiles a rule. Panics only on a malformed pattern, which is a
    /// programming error caught by the rule's own tests.
    pub fn new(entity: EntityKind, pattern_id: &'static str, pattern: &str) -> Self {
        Self {
            entity,
            pattern_id,
            regex: Regex::new(pattern).expect("invalid regex in regex rule"),
        }
    }
}

/// Scans text with a set of regex rules, emitting one candidate per match.
pub struct RegexDetector {
    name: &'static str,
    entities: Vec<EntityKind>,
    rules: Vec<RegexRule>,
}

impl RegexDetector {
    pub fn new(name: &'static str, rules: Vec<RegexRule>) -> Self {
        let mut entities: Vec<EntityKind> = rules.iter().map(|r| r.entity).collect();
        entities.sort_by_key(|e| e.label());
        entities.dedup();
        Self {
            name,
            entities,
            rules,
        }
    }
}

impl Detector for RegexDetector {
    fn name(&self) -> &'static str {
        self.name
    }

    fn entities(&self) -> &[EntityKind] {
        &self.entities
    }

    fn scan(&self, input: &str) -> Vec<Candidate> {
        let mut out = Vec::new();
        for rule in &self.rules {
            for m in rule.regex.find_iter(input) {
                // Guard against matches that are not on char boundaries, which
                // the regex engine will not produce but we assert defensively.
                if !input.is_char_boundary(m.start()) || !input.is_char_boundary(m.end()) {
                    continue;
                }
                let span = Span::new(m.start(), m.end());
                let cand = Candidate::new(rule.entity, span, m.as_str()).with_evidence(
                    Evidence::FormatMatch {
                        pattern_id: rule.pattern_id.to_string(),
                    },
                );
                out.push(cand);
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_matches() {
        let d = RegexDetector::new(
            "test",
            vec![RegexRule::new(
                EntityKind::NgNin,
                "ng_nin",
                r"\b[1-9]\d{10}\b",
            )],
        );
        let out = d.scan("my NIN is 13478900989 today");
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].raw, "13478900989");
        assert_eq!(out[0].span, Span::new(10, 21));
    }

    #[test]
    fn entities_deduplicated() {
        let d = RegexDetector::new(
            "test",
            vec![
                RegexRule::new(EntityKind::NgNin, "a", r"\b1\d{10}\b"),
                RegexRule::new(EntityKind::NgNin, "b", r"\b2\d{10}\b"),
            ],
        );
        assert_eq!(d.entities().len(), 1);
    }
}
