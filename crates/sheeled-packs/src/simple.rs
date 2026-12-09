//! A builder for country packs that need only regex detectors.
//!
//! Several packs follow the same shape: a handful of regex entities, an anchor
//! list, a scoring policy, a Rego bundle and regulator metadata. Repeating the
//! `CountryPack` impl for each is noise, so this builder captures the common
//! case. A pack that needs a custom detector (like South Africa's Luhn ID or
//! Egypt's structural ID) implements `CountryPack` directly instead.

use sheeled_core::{
    BreachNotification, CountryPack, Detector, EntityKind, Jurisdiction, PolicyRef, RegulatorInfo,
    ScoringPolicy, SensitivityRule, Uncertainty,
};
use sheeled_detect::{RegexDetector, RegexRule};

/// A country pack assembled from regex rules and metadata.
pub struct SimplePack {
    code: Jurisdiction,
    /// `(entity, pattern_id, regex)` triples.
    rules: Vec<(EntityKind, &'static str, String)>,
    anchors: Vec<(EntityKind, Vec<&'static str>)>,
    scoring: ScoringPolicy,
    sensitive: Vec<SensitivityRule>,
    transfer_bundle: &'static str,
    breach: Option<BreachNotification>,
    regulator: RegulatorInfo,
    uncertainties: Vec<Uncertainty>,
}

impl SimplePack {
    pub fn builder(code: Jurisdiction, transfer_bundle: &'static str) -> SimplePackBuilder {
        SimplePackBuilder {
            code,
            rules: Vec::new(),
            anchors: Vec::new(),
            sensitive: Vec::new(),
            transfer_bundle,
            breach: None,
            regulator: None,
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
    sensitive: Vec<SensitivityRule>,
    transfer_bundle: &'static str,
    breach: Option<BreachNotification>,
    regulator: Option<RegulatorInfo>,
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

    pub fn sensitive(mut self, entity: EntityKind, sensitivity: sheeled_core::Sensitivity) -> Self {
        self.sensitive.push(SensitivityRule {
            entity,
            sensitivity,
        });
        self
    }

    pub fn breach_notification(mut self, b: BreachNotification) -> Self {
        self.breach = Some(b);
        self
    }

    pub fn regulator(mut self, r: RegulatorInfo) -> Self {
        self.regulator = Some(r);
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
            sensitive: self.sensitive,
            transfer_bundle: self.transfer_bundle,
            breach: self.breach,
            regulator: self.regulator.unwrap_or_else(|| RegulatorInfo {
                name: String::new(),
                law: String::new(),
                in_force_since: String::new(),
                enforcement_note: String::new(),
            }),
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

    fn sensitive_categories(&self) -> Vec<SensitivityRule> {
        self.sensitive.clone()
    }

    fn transfer_policy(&self) -> PolicyRef {
        PolicyRef {
            bundle: self.transfer_bundle,
        }
    }

    fn breach_notification(&self) -> Option<BreachNotification> {
        self.breach.clone()
    }

    fn regulator(&self) -> RegulatorInfo {
        self.regulator.clone()
    }

    fn uncertainties(&self) -> Vec<Uncertainty> {
        self.uncertainties.clone()
    }
}
