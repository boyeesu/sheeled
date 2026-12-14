//! The detection engine.
//!
//! `Engine` owns the loaded country packs and ties the pipeline together:
//!
//! ```text
//! text -> detectors (candidates) -> anchors (context evidence)
//!      -> resolver (findings) -> (optional) NER evidence
//! ```
//!
//! The engine is jurisdiction-aware: each pack contributes its own detectors,
//! anchors, scoring and uncertainties, and findings are attributed to the
//! pack's jurisdiction.

use sheeled_anchor::ContextAnchors;
use sheeled_core::{
    Candidate, CountryPack, EntityKind, EntityRule, Evidence, Finding, Jurisdiction, Resolver,
    ScoringPolicy,
};
use sheeled_ner::{ContentChecker, ContentHit, NerBackend, NerTag};
use sheeled_packs::pack_for;
use std::sync::Arc;

/// Entities detected everywhere, regardless of jurisdiction, plus the scoring
/// rule that lets them fire on format alone.
///
/// An email address and an E.164 phone number are personal data under every
/// African regime, so they are not a country's business to opt into.
fn universal_rules() -> Vec<EntityRule> {
    vec![
        EntityRule::format_sufficient(EntityKind::EmailAddress),
        EntityRule::format_sufficient(EntityKind::PhoneNumber),
        // A postal address has a strong structural signal (a house number next
        // to a street type), so the format is trusted on its own.
        EntityRule::format_sufficient(EntityKind::Address),
        // A person's name does not: the candidate detector cannot tell a name
        // from any other capitalized run, so it needs a gazetteer hit or a
        // model score before it fires.
        EntityRule::anchored(EntityKind::Person),
        // Credentials fire on format: a vendor prefix (`sk-`, `AKIA`, `ghp_`)
        // or an unambiguous structure (a PEM header, a JWT, a connection string
        // with an inline password) is distinctive enough to stand alone. These
        // are not "African PII" but they are the other half of what leaks
        // through a gateway, and their agent is a security incident.
        EntityRule::format_sufficient(EntityKind::ApiKey),
        EntityRule::format_sufficient(EntityKind::CloudAccessKey),
        EntityRule::format_sufficient(EntityKind::PrivateKey),
        EntityRule::format_sufficient(EntityKind::ConnectionString),
        EntityRule::format_sufficient(EntityKind::JsonWebToken),
        // A generic `password = "..."` assignment is anchored by the pattern
        // itself: it does not match unless a secret-naming key word precedes the
        // value, so the regex is its own context and it fires on format.
        EntityRule::format_sufficient(EntityKind::GenericSecret),
    ]
}

/// The detection engine.
pub struct Engine {
    packs: Vec<LoadedPack>,
    /// An optional NER backend whose tags become supporting evidence.
    ner: Option<Arc<dyn NerBackend>>,
    /// An optional content-safety checker.
    content: Option<Arc<ContentChecker>>,
    /// Cross-cutting PII detectors (structured and unstructured), shared by all
    /// packs.
    universal: Vec<Box<dyn sheeled_core::Detector>>,
    /// Minimum NER confidence to support an anchored entity.
    ner_threshold: f32,
}

struct LoadedPack {
    pack: Box<dyn CountryPack>,
    anchors: ContextAnchors,
    scoring: ScoringPolicy,
}

/// Configuration for building an engine.
#[derive(Clone, Debug)]
pub struct EngineConfig {
    /// Jurisdictions to load. Empty means "all shipped packs".
    pub jurisdictions: Vec<Jurisdiction>,
    /// Anchor window, in tokens.
    pub anchor_window: u16,
    /// Whether to load the built-in gazetteer NER backend.
    pub use_gazetteer_ner: bool,
    /// Whether to load the built-in content-safety lexicons.
    pub use_content_safety: bool,
    /// Minimum NER confidence to support an anchored entity. See
    /// [`sheeled_core::Resolver::with_ner_threshold`].
    pub ner_threshold: f32,
}

impl Default for EngineConfig {
    fn default() -> Self {
        Self {
            jurisdictions: Vec::new(),
            anchor_window: 6,
            use_gazetteer_ner: true,
            use_content_safety: false,
            ner_threshold: sheeled_core::DEFAULT_NER_THRESHOLD,
        }
    }
}

impl Engine {
    /// Build an engine from configuration.
    pub fn new(config: EngineConfig) -> Self {
        let packs: Vec<Box<dyn CountryPack>> = if config.jurisdictions.is_empty() {
            sheeled_packs::all_packs()
        } else {
            config
                .jurisdictions
                .iter()
                .filter_map(|j| pack_for(j.code()))
                .collect()
        };

        let loaded = packs
            .into_iter()
            .map(|pack| {
                let mut anchors = ContextAnchors::new(config.anchor_window);
                for (entity, keywords) in pack.anchors() {
                    anchors.add(entity, &keywords);
                }
                // Add the cross-cutting entities' scoring rules. They are not
                // in any pack (no country owns an email address), so without
                // this the resolver would drop them.
                let mut scoring = pack.scoring();
                for rule in universal_rules() {
                    if scoring.rule_for(rule.entity).is_none() {
                        scoring.rules.push(rule);
                    }
                }
                LoadedPack {
                    pack,
                    anchors,
                    scoring,
                }
            })
            .collect();

        let ner: Option<Arc<dyn NerBackend>> = if config.use_gazetteer_ner {
            Some(Arc::new(sheeled_ner::GazetteerNer::new()))
        } else {
            None
        };
        let content = if config.use_content_safety {
            Some(Arc::new(ContentChecker::new()))
        } else {
            None
        };

        Self {
            packs: loaded,
            ner,
            content,
            universal: vec![
                Box::new(sheeled_detect::universal::detector()),
                // Secrets fire on format alone, so they run for every pack,
                // like email and phone. A leaked credential is a security
                // incident whether or not it is "African PII".
                Box::new(sheeled_detect::secrets::detector()),
                Box::new(sheeled_detect::address::detector()),
                Box::new(sheeled_detect::person::PersonDetector),
            ],
            ner_threshold: config.ner_threshold,
        }
    }

    /// Replace the NER backend.
    ///
    /// The default is the gazetteer (or none). A deployment that has trained a
    /// model passes its backend here — for example the `onnx` backend from
    /// `sheeled-ner` — and its tags join the resolver as supporting evidence
    /// exactly like a checksum or an anchor.
    ///
    /// Note that a model is *supporting* evidence: the resolver still decides,
    /// so a model cannot on its own turn a bare digit run into a finding.
    pub fn with_ner(mut self, ner: Arc<dyn NerBackend>) -> Self {
        self.ner = Some(ner);
        self
    }

    /// Remove any NER backend, leaving a rules-only engine.
    pub fn without_ner(mut self) -> Self {
        self.ner = None;
        self
    }

    /// Scan text against every loaded pack and return findings.
    pub fn scan(&self, input: &str) -> Vec<Finding> {
        let mut findings = Vec::new();
        for lp in &self.packs {
            findings.extend(self.scan_with_pack(lp, input));
        }
        // De-duplicate overlapping findings of the same entity, keeping the
        // highest confidence.
        find_and_dedup(findings)
    }

    /// Scan but restrict to a single jurisdiction.
    pub fn scan_jurisdiction(&self, input: &str, jurisdiction: Jurisdiction) -> Vec<Finding> {
        let mut findings = Vec::new();
        for lp in &self.packs {
            if lp.pack.code() == jurisdiction {
                findings.extend(self.scan_with_pack(lp, input));
            }
        }
        find_and_dedup(findings)
    }

    fn scan_with_pack(&self, lp: &LoadedPack, input: &str) -> Vec<Finding> {
        let mut candidates = Vec::new();
        for detector in lp.pack.detectors() {
            candidates.extend(detector.scan(input));
        }
        // Country-agnostic PII (email, E.164 phone, addresses, names) is found
        // for every pack.
        for d in &self.universal {
            candidates.extend(d.scan(input));
        }

        // Attach context evidence.
        lp.anchors.annotate(input, &mut candidates);

        // Attach NER evidence: a tag that overlaps a candidate strengthens it.
        if let Some(ner) = &self.ner {
            let tags = ner.tag(input);
            attach_ner(&tags, &mut candidates, ner.name(), ner.is_dictionary());
        }

        // Resolve.
        let resolver = Resolver::new(lp.scoring.clone(), lp.pack.code())
            .with_uncertainties(lp.pack.uncertainties())
            .with_ner_threshold(self.ner_threshold);
        resolver.resolve(input, candidates)
    }

    /// Scan text for content-safety hits (toxicity, fraud patterns).
    ///
    /// Returns an empty vector when no content checker is configured.
    pub fn scan_content(&self, input: &str) -> Vec<ContentHit> {
        match &self.content {
            Some(c) => c.scan(input),
            None => Vec::new(),
        }
    }

    /// The loaded jurisdictions.
    pub fn jurisdictions(&self) -> Vec<Jurisdiction> {
        self.packs.iter().map(|p| p.pack.code()).collect()
    }

    /// The entity kinds each loaded jurisdiction can emit, sorted by label.
    ///
    /// Derived from the packs' own detectors rather than a hand-maintained list,
    /// so it cannot drift from what the engine actually recognises — announcing
    /// an entity no detector emits is the kind of documentation bug a caller
    /// only discovers by never receiving it.
    pub fn jurisdiction_entities(&self) -> Vec<(Jurisdiction, Vec<String>)> {
        self.packs
            .iter()
            .map(|p| {
                let mut labels: Vec<String> = p
                    .pack
                    .detectors()
                    .iter()
                    .flat_map(|d| d.entities().iter().map(|e| e.label().to_string()))
                    .collect();
                labels.sort();
                labels.dedup();
                (p.pack.code(), labels)
            })
            .collect()
    }
}

fn find_and_dedup(mut findings: Vec<Finding>) -> Vec<Finding> {
    // A credential that *contains* another finding wins: the `hunter2@db.internal`
    // inside `postgres://admin:hunter2@db.internal/...` is not an email address,
    // it is part of a connection string, and reporting it as an email hides the
    // fact that a password is present. Drop any finding strictly inside a
    // higher-priority credential span.
    findings = suppress_inside_credentials(findings);

    // Sort by span start, then by confidence (High first).
    findings.sort_by(|a, b| {
        a.span
            .start
            .cmp(&b.span.start)
            .then_with(|| b.confidence.cmp(&a.confidence))
    });

    let mut out: Vec<Finding> = Vec::new();
    for f in findings {
        // Skip if an earlier, higher-confidence finding for the same entity
        // overlaps this one.
        let dup = out.iter().any(|e| {
            e.entity == f.entity && overlaps(e.span, f.span) && e.confidence >= f.confidence
        });
        if dup {
            continue;
        }

        // NIN and BVN (and any other pair with an identical format) can both
        // claim the same span. Keep only the one whose anchoring evidence is
        // stronger; ties go to the first seen.
        if let Some(existing) = out
            .iter()
            .position(|e| e.span == f.span && mutually_exclusive(e.entity, f.entity))
        {
            let keep_new = anchor_strength(&f) > anchor_strength(&out[existing]);
            if keep_new {
                out[existing] = f;
            }
        } else {
            out.push(f);
        }
    }
    out
}

/// Drop findings wholly contained in a credential finding.
///
/// Credentials are structured and specific; a sub-span inside one is almost
/// always a coincidental shape match (an email-shaped `user:pass@host`). The
/// credential finding is the truthful, higher-severity answer, so the inner
/// finding is noise that would mislead a reader about what leaked.
fn suppress_inside_credentials(findings: Vec<Finding>) -> Vec<Finding> {
    // A generic `SECRET` (a keyed assignment) should yield to a more specific
    // credential at the same or enclosing span — `sk-...` is an API_KEY, and
    // saying "SECRET" too is redundant noise on the same text.
    let specific: Vec<sheeled_core::Span> = findings
        .iter()
        .filter(|f| {
            matches!(
                f.entity,
                EntityKind::ApiKey
                    | EntityKind::CloudAccessKey
                    | EntityKind::PrivateKey
                    | EntityKind::ConnectionString
                    | EntityKind::JsonWebToken
            )
        })
        .map(|f| f.span)
        .collect();

    let credential_spans: Vec<sheeled_core::Span> = findings
        .iter()
        .filter(|f| f.sensitivity == sheeled_core::Sensitivity::Credential)
        .map(|f| f.span)
        .collect();

    findings
        .into_iter()
        .filter(|f| {
            // The generic catch-all drops when a specific credential overlaps.
            if f.entity == EntityKind::GenericSecret
                && specific.iter().any(|s| overlaps(*s, f.span))
            {
                return false;
            }
            // Keep every credential.
            if f.sensitivity == sheeled_core::Sensitivity::Credential {
                return true;
            }
            // Drop anything strictly inside a credential span (the email-shaped
            // `user:pass@host` inside a connection string, say).
            !credential_spans
                .iter()
                .any(|s| s.start <= f.span.start && f.span.end <= s.end && *s != f.span)
        })
        .collect()
}

/// Entities that describe the same kind of value and therefore cannot both be
/// correct for one span.
fn mutually_exclusive(a: EntityKind, b: EntityKind) -> bool {
    use EntityKind::*;
    let group = |e: EntityKind| match e {
        NgNin | NgBvn => 1,          // both bare 11-digit identifiers
        NgTinJtb | NgTaxId2026 => 2, // both bare digit strings
        _ => 0,
    };
    let (ga, gb) = (group(a), group(b));
    ga != 0 && ga == gb && a != b
}

/// Lower anchor distance is stronger; a missing anchor is weakest.
fn anchor_strength(f: &Finding) -> i64 {
    f.rationale
        .iter()
        .filter(|r| r.kind == "context")
        .filter_map(|r| {
            // detail looks like "NIN (+1 tokens)"
            r.detail
                .rsplit_once("(+")
                .and_then(|(_, rest)| rest.trim_end_matches(" tokens)").parse::<i64>().ok())
        })
        .min()
        .map(|d| i64::MAX - d)
        .unwrap_or(i64::MIN)
}

fn overlaps(a: sheeled_core::Span, b: sheeled_core::Span) -> bool {
    a.start < b.end && b.start < a.end
}

/// Whether a tag may support a candidate of the given entity.
///
/// The rule differs by *kind of backend*, which is why `dictionary` is passed
/// in rather than inferred from the tag:
///
/// - A statistical **model** predicts a concrete entity (`NG_NIN`, `PERSON`).
///   Its tag supports exactly that entity. Matching on span alone was a bug,
///   because NIN and BVN share the 11-digit shape and one tag would fire both.
/// - A curated **dictionary** (the gazetteer) does not emit `EntityKind`s that
///   always line up with candidates — it tags a *word* as a name part or a
///   place. Its `entity` field is therefore advisory, and support is decided by
///   its label: `GIVEN_NAME`/`SURNAME` support a `PERSON` candidate and `PLACE`
///   supports an `ADDRESS` candidate. Nothing else does — in particular a
///   `LANGUAGE` tag supports nothing, even though it carries an entity so the
///   field is populated.
fn tag_supports(tag: &NerTag, entity: EntityKind, dictionary: bool) -> bool {
    if !dictionary {
        return tag.entity == entity;
    }
    matches!(
        (tag.label.as_str(), entity),
        ("GIVEN_NAME" | "SURNAME", EntityKind::Person) | ("PLACE", EntityKind::Address)
    )
}

/// Attach NER evidence to any candidate whose span overlaps a supporting tag.
///
/// A statistical model's tag becomes [`Evidence::NerScore`]; a curated
/// dictionary's tag becomes [`Evidence::DictionaryHit`]. The two are kept apart
/// so the model-confidence threshold governs only the model. Either way this is
/// how a tag turns a bare candidate into a supported finding, without letting
/// the NER backend make the decision itself.
fn attach_ner(tags: &[NerTag], candidates: &mut [Candidate], source: &str, dictionary: bool) {
    for cand in candidates.iter_mut() {
        let best = tags
            .iter()
            .filter(|t| tag_supports(t, cand.entity, dictionary) && overlaps(t.span, cand.span))
            .max_by(|a, b| {
                a.score
                    .partial_cmp(&b.score)
                    .unwrap_or(std::cmp::Ordering::Equal)
            });
        if let Some(t) = best {
            cand.evidence.push(if dictionary {
                Evidence::DictionaryHit {
                    source: source.to_string(),
                    term: t.label.clone(),
                }
            } else {
                Evidence::NerScore {
                    model: source.to_string(),
                    score: t.score,
                }
            });
        }
    }
}

/// Convenience: entities the engine can currently detect.
pub fn known_entities() -> Vec<EntityKind> {
    sheeled_packs::all_entities()
}

#[cfg(test)]
mod tests {
    use super::*;
    use sheeled_core::Confidence;

    fn engine() -> Engine {
        Engine::new(EngineConfig::default())
    }

    #[test]
    fn detects_nin_with_anchor() {
        let e = engine();
        let out = e.scan("Customer NIN: 13478900989");
        assert!(out.iter().any(|f| f.entity == EntityKind::NgNin));
    }

    #[test]
    fn suppresses_bare_nin() {
        let e = engine();
        let out = e.scan("reference 13478900989");
        assert!(!out.iter().any(|f| f.entity == EntityKind::NgNin));
    }

    /// A backend that tags whatever it is given as a person name, as if it were
    /// certain.
    struct NameNer;
    impl NerBackend for NameNer {
        fn name(&self) -> &'static str {
            "name"
        }
        fn tag(&self, input: &str) -> Vec<NerTag> {
            vec![NerTag {
                entity: EntityKind::Person,
                span: sheeled_core::Span::new(0, input.len()),
                score: 0.99,
                label: "PERSON".to_string(),
            }]
        }
    }

    #[test]
    fn ner_supports_a_person_candidate() {
        // The `Person` detector turns a capitalized run into a *candidate*, and
        // a model that tags it `PERSON` supplies the support the resolver needs.
        // This is the mechanism by which a model adds unstructured-PII recall.
        let e = Engine::new(EngineConfig {
            use_gazetteer_ner: false,
            ..Default::default()
        })
        .with_ner(std::sync::Arc::new(NameNer));
        let out = e.scan("Chidinma loves jollof rice");
        assert!(
            out.iter().any(|f| f.entity == EntityKind::Person),
            "the model tag should carry the name candidate: {out:?}"
        );
    }

    #[test]
    fn ner_cannot_invent_a_candidate() {
        // NER evidence attaches to *candidates*; it never creates one. A model
        // that tags a lowercase run as `PERSON` has nothing to attach to, so no
        // finding appears. This is why a model is an assist, not a detector.
        struct AllPerson;
        impl NerBackend for AllPerson {
            fn name(&self) -> &'static str {
                "all"
            }
            fn tag(&self, input: &str) -> Vec<NerTag> {
                vec![NerTag {
                    entity: EntityKind::Person,
                    span: sheeled_core::Span::new(0, input.len()),
                    score: 0.99,
                    label: "PERSON".to_string(),
                }]
            }
        }
        let e = Engine::new(EngineConfig {
            use_gazetteer_ner: false,
            ..Default::default()
        })
        .with_ner(std::sync::Arc::new(AllPerson));
        // All lowercase: the person detector emits no candidate.
        let out = e.scan("jollof rice is nice");
        assert!(
            !out.iter().any(|f| f.entity == EntityKind::Person),
            "a model must not invent a candidate: {out:?}"
        );
    }

    #[test]
    fn detects_an_address_on_format() {
        // An address carries a structural signal (a house number next to a
        // street type), so it needs no context anchor or model.
        let out = engine().scan("I live at 12 Adeola Odeku Street, Lagos.");
        assert!(
            out.iter().any(|f| f.entity == EntityKind::Address),
            "an address should be detected on format: {out:?}"
        );
    }

    #[test]
    fn a_person_name_needs_support() {
        // Without a gazetteer or model, a capitalized run is only a candidate.
        let bare = Engine::new(EngineConfig {
            use_gazetteer_ner: false,
            ..Default::default()
        })
        .scan("Chidinma Nwachukwu arrived");
        assert!(
            !bare.iter().any(|f| f.entity == EntityKind::Person),
            "a name must not fire without support: {bare:?}"
        );

        // The default gazetteer recognises both tokens, so it fires.
        let with_gaz = engine().scan("Chidinma Nwachukwu arrived");
        assert!(
            with_gaz.iter().any(|f| f.entity == EntityKind::Person),
            "the gazetteer should support a known name: {with_gaz:?}"
        );
    }

    #[test]
    fn a_bare_place_is_not_an_address() {
        let out = engine().scan("She lives in Lagos now.");
        assert!(
            !out.iter().any(|f| f.entity == EntityKind::Address),
            "a bare place name is not a postal address: {out:?}"
        );
    }

    #[test]
    fn ner_can_support_an_anchored_candidate_that_lacks_a_keyword() {
        // The real value of a model: an anchored entity whose keyword is
        // missing. A bare 11-digit run is a candidate but is suppressed without
        // support; a confident NER tag supplies that support.
        let bare = Engine::new(EngineConfig {
            use_gazetteer_ner: false,
            ..Default::default()
        })
        .scan("send 13478900989 today");
        assert!(
            !bare.iter().any(|f| f.entity == EntityKind::NgNin),
            "without NER the bare NIN must stay suppressed"
        );

        struct NinNer;
        impl NerBackend for NinNer {
            fn name(&self) -> &'static str {
                "nin"
            }
            fn tag(&self, _: &str) -> Vec<NerTag> {
                vec![NerTag {
                    entity: EntityKind::NgNin,
                    span: sheeled_core::Span::new(5, 16),
                    score: 0.99,
                    label: "B-NG_NIN".to_string(),
                }]
            }
        }
        let with_ner = Engine::new(EngineConfig {
            use_gazetteer_ner: false,
            ..Default::default()
        })
        .with_ner(std::sync::Arc::new(NinNer))
        .scan("send 13478900989 today");
        assert!(
            with_ner.iter().any(|f| f.entity == EntityKind::NgNin),
            "a confident NER tag should let the anchored candidate fire: {with_ner:?}"
        );
    }

    #[test]
    fn detects_nuban_with_anchor() {
        // A NUBAN needs an anchor: its bank code is unknown, so the checksum is
        // supporting evidence only.
        let e = engine();
        let out = e.scan("account 0123456785");
        assert!(out
            .iter()
            .any(|f| f.entity == EntityKind::NgNuban && f.confidence == Confidence::High));
    }

    #[test]
    fn detects_nigerian_phone() {
        let e = engine();
        let out = e.scan("call +2348021234567");
        assert!(out.iter().any(|f| f.entity == EntityKind::NgPhone));
    }

    #[test]
    fn nin_label_wins_over_bvn_for_same_span() {
        let e = engine();
        // One number, labelled NIN. It must not also be reported as a BVN.
        let out = e.scan("Customer NIN 13478900989.");
        let at_span: Vec<_> = out
            .iter()
            .filter(|f| f.span.start == 13)
            .map(|f| f.entity)
            .collect();
        assert_eq!(at_span, vec![EntityKind::NgNin], "got {at_span:?}");
    }

    #[test]
    fn bvn_label_wins_over_nin_for_same_span() {
        let e = engine();
        let out = e.scan("The BVN is 22134567890 for this customer.");
        let at_span: Vec<_> = out
            .iter()
            .filter(|f| f.span.start == 11)
            .map(|f| f.entity)
            .collect();
        assert_eq!(at_span, vec![EntityKind::NgBvn], "got {at_span:?}");
    }

    #[test]
    fn realistic_row_labels_each_number_once() {
        let e = engine();
        let out = e.scan("Customer NIN 13478900989, BVN 22134567890, account 0123456785.");
        let nin_spans: Vec<_> = out
            .iter()
            .filter(|f| f.entity == EntityKind::NgNin)
            .collect();
        let bvn_spans: Vec<_> = out
            .iter()
            .filter(|f| f.entity == EntityKind::NgBvn)
            .collect();
        assert_eq!(nin_spans.len(), 1, "exactly one NIN: {out:?}");
        assert_eq!(bvn_spans.len(), 1, "exactly one BVN: {out:?}");
        assert_eq!(
            nin_spans[0].slice("Customer NIN 13478900989, BVN 22134567890, account 0123456785."),
            "13478900989"
        );
        assert_eq!(
            bvn_spans[0].slice("Customer NIN 13478900989, BVN 22134567890, account 0123456785."),
            "22134567890"
        );
    }

    #[test]
    fn content_scan_is_off_by_default() {
        let e = engine();
        assert!(e.scan_content("please send your pin").is_empty());
    }

    #[test]
    fn content_scan_finds_fraud_with_the_lexicons() {
        let e = Engine::new(EngineConfig {
            use_content_safety: true,
            ..Default::default()
        });
        let hits = e.scan_content("Kindly send your pin to verify your account");
        assert!(!hits.is_empty(), "expected a fraud hit");
    }

    #[test]
    fn ner_tags_reach_the_resolver_as_evidence() {
        // A detector that always emits a bare PERSON candidate for a span lets
        // us observe whether the gazetteer NER contributes supporting evidence.
        use sheeled_core::{Candidate, Detector, Evidence, Span};

        struct AlwaysPerson;
        impl Detector for AlwaysPerson {
            fn name(&self) -> &'static str {
                "always"
            }
            fn entities(&self) -> &[EntityKind] {
                const E: &[EntityKind] = &[EntityKind::Person];
                E
            }
            fn scan(&self, _input: &str) -> Vec<Candidate> {
                // A span covering the given name so the gazetteer tag overlaps.
                vec![
                    Candidate::new(EntityKind::Person, Span::new(0, 8), "Chidinma").with_evidence(
                        Evidence::FormatMatch {
                            pattern_id: "test".to_string(),
                        },
                    ),
                ]
            }
        }

        // The gazetteer tags "Chidinma" as a given name, which overlaps and
        // supplies dictionary evidence on the PERSON candidate.
        let mut cands = AlwaysPerson.scan("Chidinma");
        let tags = sheeled_ner::GazetteerNer::new().tag("Chidinma");
        assert!(!tags.is_empty(), "gazetteer should tag a known given name");
        attach_ner(&tags, &mut cands, "gazetteer", true);
        assert!(
            cands[0]
                .evidence
                .iter()
                .any(|e| matches!(e, Evidence::DictionaryHit { .. })),
            "dictionary evidence should attach to the overlapping candidate"
        );
    }

    #[test]
    fn ner_tag_of_another_entity_does_not_support() {
        // Regression: NIN and BVN are both 11 digits, so a model tag on the
        // same span must not strengthen a candidate of a *different* entity.
        // Matching on span alone fired both and was the single largest source
        // of false positives in the end-to-end evaluation.
        use sheeled_core::{Candidate, Evidence, Span};

        let mut cands = vec![
            Candidate::new(EntityKind::NgNin, Span::new(0, 11), "13478900989").with_evidence(
                Evidence::FormatMatch {
                    pattern_id: "test".to_string(),
                },
            ),
        ];

        let bvn_tag = NerTag {
            entity: EntityKind::NgBvn,
            span: Span::new(0, 11),
            score: 0.999,
            label: "NG_BVN".to_string(),
        };
        attach_ner(&[bvn_tag], &mut cands, "test", false);
        assert!(
            !cands[0]
                .evidence
                .iter()
                .any(|e| matches!(e, Evidence::NerScore { .. })),
            "a BVN tag must not support a NIN candidate"
        );

        // A matching tag does attach.
        let nin_tag = NerTag {
            entity: EntityKind::NgNin,
            span: Span::new(0, 11),
            score: 0.999,
            label: "NG_NIN".to_string(),
        };
        attach_ner(&[nin_tag], &mut cands, "test", false);
        assert!(
            cands[0]
                .evidence
                .iter()
                .any(|e| matches!(e, Evidence::NerScore { .. })),
            "a matching entity tag must attach"
        );
    }

    #[test]
    fn gazetteer_tags_support_only_their_entity() {
        // A dictionary tag's support is decided by its *label*: a GIVEN_NAME
        // supports a PERSON candidate and a PLACE supports an ADDRESS
        // candidate, and neither supports a concrete identifier. A LANGUAGE tag
        // supports nothing at all, even though it carries an entity.
        use sheeled_core::Span;
        let name = NerTag {
            entity: EntityKind::Person,
            span: Span::new(0, 8),
            score: 0.6,
            label: "GIVEN_NAME".to_string(),
        };
        assert!(tag_supports(&name, EntityKind::Person, true));
        assert!(!tag_supports(&name, EntityKind::NgNin, true));
        assert!(!tag_supports(&name, EntityKind::Address, true));

        let place = NerTag {
            entity: EntityKind::Address,
            span: Span::new(0, 8),
            score: 0.6,
            label: "PLACE".to_string(),
        };
        assert!(tag_supports(&place, EntityKind::Address, true));
        assert!(!tag_supports(&place, EntityKind::Person, true));

        let language = NerTag {
            entity: EntityKind::Address,
            span: Span::new(0, 8),
            score: 0.6,
            label: "LANGUAGE".to_string(),
        };
        assert!(!tag_supports(&language, EntityKind::Address, true));
        assert!(!tag_supports(&language, EntityKind::Person, true));

        // A model tag is judged by its entity, not its label string.
        let model_name = NerTag {
            entity: EntityKind::Person,
            span: Span::new(0, 8),
            score: 0.9,
            label: "PERSON".to_string(),
        };
        assert!(tag_supports(&model_name, EntityKind::Person, false));
        assert!(!tag_supports(&model_name, EntityKind::NgNin, false));

        let concrete = NerTag {
            entity: EntityKind::NgBvn,
            span: Span::new(0, 8),
            score: 0.9,
            label: "NG_BVN".to_string(),
        };
        assert!(!tag_supports(&concrete, EntityKind::NgNin, false));
    }
}
