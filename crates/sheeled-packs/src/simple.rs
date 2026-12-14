//! A builder for country packs that need only regex detectors.
//!
//! Several packs follow the same shape: a handful of regex entities, an anchor
//! list, a scoring policy and some uncertainty notes. Repeating the
//! `CountryPack` impl for each is noise, so this builder captures the common
//! case. A pack that needs a custom detector (like South Africa's Luhn ID or
//! Egypt's structural ID) implements `CountryPack` directly instead.

use sheeled_core::{CountryPack, Detector, EntityKind, Jurisdiction, ScoringPolicy, Uncertainty};
use sheeled_detect::{RegexDetector, RegexRule};

/// A country pack assembled from regex rules.
pub struct SimplePack {
    code: Jurisdiction,
    /// `(entity, pattern_id, regex)` triples.
    rules: Vec<(EntityKind, &'static str, String)>,
    anchors: Vec<(EntityKind, Vec<&'static str>)>,
    scoring: ScoringPolicy,
    uncertainties: Vec<Uncertainty>,
}

impl SimplePack {
    pub fn builder(code: Jurisdiction) -> SimplePackBuilder {
        SimplePackBuilder {
            code,
            rules: Vec::new(),
            anchors: Vec::new(),
            uncertainties: Vec::new(),
            scoring: ScoringPolicy::new(Vec::new()),
        }
    }
}

/// Builder for [`SimplePack`].
pub struct SimplePackBuilder {
    code: Jurisdiction,
    rules: Vec<(EntityKind, &'static str, String)>,
    anchors: Vec<(EntityKind, Vec<&'static str>)>,
    uncertainties: Vec<Uncertainty>,
    scoring: ScoringPolicy,
}

impl SimplePackBuilder {
    pub fn rule(mut self, entity: EntityKind, pattern_id: &'static str, regex: &str) -> Self {
        self.rules.push((entity, pattern_id, regex.to_string()));
        self
    }

    pub fn anchors(mut self, entity: EntityKind, keywords: &[&'static str]) -> Self {
        self.anchors.push((entity, keywords.to_vec()));
        self
    }

    pub fn scoring(mut self, scoring: ScoringPolicy) -> Self {
        self.scoring = scoring;
        self
    }

    pub fn uncertainty(mut self, u: Uncertainty) -> Self {
        self.uncertainties.push(u);
        self
    }

    pub fn build(self) -> SimplePack {
        SimplePack {
            code: self.code,
            rules: self.rules,
            anchors: self.anchors,
            scoring: self.scoring,
            uncertainties: self.uncertainties,
        }
    }
}

impl CountryPack for SimplePack {
    fn code(&self) -> Jurisdiction {
        self.code
    }

    fn detectors(&self) -> Vec<Box<dyn Detector>> {
        let rules: Vec<RegexRule> = self
            .rules
            .iter()
            .map(|(e, id, re)| RegexRule::new(*e, id, re))
            .collect();
        vec![Box::new(RegexDetector::new("simple", rules))]
    }

    fn scoring(&self) -> ScoringPolicy {
        self.scoring.clone()
    }

    fn anchors(&self) -> Vec<(EntityKind, Vec<&'static str>)> {
        self.anchors.clone()
    }

    fn uncertainties(&self) -> Vec<Uncertainty> {
        self.uncertainties.clone()
    }
}
