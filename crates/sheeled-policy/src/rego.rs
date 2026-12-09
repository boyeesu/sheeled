//! The Rego policy engine.
//!
//! Bundles are compiled into an embedded OPA interpreter at startup. By default
//! the bundles shipped with Sheeled are embedded into the binary, so the engine
//! works offline and in air-gapped deployments. An operator may instead point
//! the engine at a directory of `.rego` files to override or extend them.
//!
//! A bundle at `policies/<jurisdiction>/*.rego` with package `sheeled.<code>`
//! must define a `decision` rule returning an object like
//! `{"decision": "ALLOW", "reason": "..."}`.

use crate::{PolicyDecision, PolicyEngine, PolicyError, PolicyInput};
use sheeled_core::Jurisdiction;
use std::path::Path;

/// Policy bundles embedded in the binary, as `(module_path, source)`.
///
/// This is the offline-safe default so that a self-hosted or air-gapped
/// deployment needs no external policy files.
pub const EMBEDDED: &[(&str, &str)] = &[
    (
        "policies/ng/transfer.rego",
        include_str!("../../../policies/ng/transfer.rego"),
    ),
    (
        "policies/ng/aml.rego",
        include_str!("../../../policies/ng/aml.rego"),
    ),
    (
        "policies/ke/transfer.rego",
        include_str!("../../../policies/ke/transfer.rego"),
    ),
    (
        "policies/za/transfer.rego",
        include_str!("../../../policies/za/transfer.rego"),
    ),
    (
        "policies/gh/transfer.rego",
        include_str!("../../../policies/gh/transfer.rego"),
    ),
    (
        "policies/eg/transfer.rego",
        include_str!("../../../policies/eg/transfer.rego"),
    ),
    (
        "policies/rw/transfer.rego",
        include_str!("../../../policies/rw/transfer.rego"),
    ),
    (
        "policies/ma/transfer.rego",
        include_str!("../../../policies/ma/transfer.rego"),
    ),
    (
        "policies/sn/transfer.rego",
        include_str!("../../../policies/sn/transfer.rego"),
    ),
    (
        "policies/et/transfer.rego",
        include_str!("../../../policies/et/transfer.rego"),
    ),
    (
        "policies/tz/transfer.rego",
        include_str!("../../../policies/tz/transfer.rego"),
    ),
    (
        "policies/ug/transfer.rego",
        include_str!("../../../policies/ug/transfer.rego"),
    ),
];

/// A policy module: its path and source text.
#[derive(Clone)]
struct Module {
    path: String,
    source: String,
}

/// Evaluates Rego policy bundles.
///
/// `regorus::Engine` is reference-counted and therefore not `Send`. Rather than
/// share a single interpreter across threads, this type stores the compiled
/// policy *sources* and constructs a fresh interpreter per evaluation. Policy
/// compilation is cheap relative to a network round trip, and it keeps the
/// engine `Send + Sync`, which the server needs.
pub struct RegoPolicyEngine {
    modules: Vec<Module>,
    loaded: Vec<Jurisdiction>,
}

impl RegoPolicyEngine {
    /// Build an engine from the bundles embedded in the binary.
    pub fn embedded() -> Result<Self, PolicyError> {
        let modules = EMBEDDED
            .iter()
            .map(|(p, s)| Module {
                path: (*p).to_string(),
                source: (*s).to_string(),
            })
            .collect();
        let engine = Self {
            modules,
            loaded: vec![
                Jurisdiction::NG,
                Jurisdiction::KE,
                Jurisdiction::ZA,
                Jurisdiction::GH,
                Jurisdiction::EG,
                Jurisdiction::RW,
                Jurisdiction::MA,
                Jurisdiction::SN,
                Jurisdiction::ET,
                Jurisdiction::TZ,
                Jurisdiction::UG,
            ],
        };
        // Validate that the embedded bundles compile.
        engine.build()?;
        Ok(engine)
    }

    /// Build an engine from every `.rego` file under `dir`, laid out as
    /// `dir/<jurisdiction>/*.rego`.
    pub fn from_dir(dir: impl AsRef<Path>) -> Result<Self, PolicyError> {
        let dir = dir.as_ref();
        let mut modules = Vec::new();
        let mut loaded = Vec::new();

        let entries = std::fs::read_dir(dir).map_err(|e| PolicyError::Load {
            bundle: dir.display().to_string(),
            source: Box::new(e),
        })?;

        for entry in entries.flatten() {
            let sub = entry.path();
            if !sub.is_dir() {
                continue;
            }
            if let Some(code) = sub.file_name().and_then(|s| s.to_str()) {
                if let Some(j) = Jurisdiction::from_code(code) {
                    loaded.push(j);
                }
            }
            for f in std::fs::read_dir(&sub)
                .map_err(|e| PolicyError::Load {
                    bundle: sub.display().to_string(),
                    source: Box::new(e),
                })?
                .flatten()
            {
                let p = f.path();
                if p.extension().and_then(|s| s.to_str()) == Some("rego") {
                    let source = std::fs::read_to_string(&p).map_err(|e| PolicyError::Load {
                        bundle: p.display().to_string(),
                        source: Box::new(e),
                    })?;
                    modules.push(Module {
                        path: p.display().to_string(),
                        source,
                    });
                }
            }
        }

        let engine = Self { modules, loaded };
        engine.build()?;
        Ok(engine)
    }

    /// Loaded jurisdictions.
    pub fn loaded(&self) -> &[Jurisdiction] {
        &self.loaded
    }

    /// Construct a fresh interpreter with all modules compiled in.
    fn build(&self) -> Result<regorus::Engine, PolicyError> {
        let mut engine = regorus::Engine::new();
        engine.set_rego_v1(true);
        for m in &self.modules {
            engine
                .add_policy(m.path.clone(), m.source.clone())
                .map_err(|e| PolicyError::Load {
                    bundle: m.path.clone(),
                    source: Box::new(RegoError(format!("{e}"))),
                })?;
        }
        Ok(engine)
    }

    fn eval_rule_on(
        &self,
        jurisdiction: Jurisdiction,
        rule_path: &str,
        input: &serde_json::Value,
    ) -> Result<serde_json::Value, PolicyError> {
        let mut engine = self.build()?;

        let input_json = serde_json::to_string(input)
            .map_err(|e| PolicyError::Malformed(format!("could not encode input: {e}")))?;
        let value = regorus::Value::from_json_str(&input_json)
            .map_err(|e| PolicyError::Malformed(format!("invalid policy input: {e}")))?;
        engine.set_input(value);

        let query = format!(
            "data.sheeled.{}.{}",
            jurisdiction.code().to_lowercase(),
            rule_path
        );
        let result = engine.eval_rule(query).map_err(|e| PolicyError::Eval {
            bundle: jurisdiction.code().to_string(),
            source: Box::new(RegoError(format!("{e}"))),
        })?;

        serde_json::to_value(&result)
            .map_err(|e| PolicyError::Malformed(format!("result was not JSON: {e}")))
    }

    /// Evaluate the AML flags rule for a bundle, returning any flag reasons.
    pub fn evaluate_aml(
        &self,
        jurisdiction: Jurisdiction,
        amount: f64,
    ) -> Result<Vec<String>, PolicyError> {
        let input = serde_json::json!({ "amount": amount });
        let json = self.eval_rule_on(jurisdiction, "aml.flags", &input)?;
        Ok(match json {
            serde_json::Value::Array(a) => a
                .into_iter()
                .filter_map(|v| v.get("reason").and_then(|r| r.as_str()).map(String::from))
                .collect(),
            _ => vec![],
        })
    }
}

impl PolicyEngine for RegoPolicyEngine {
    fn evaluate(&self, input: &PolicyInput) -> Result<PolicyDecision, PolicyError> {
        let jurisdiction = input.jurisdiction;
        if !self.loaded.contains(&jurisdiction) {
            return Err(PolicyError::NoBundle(jurisdiction));
        }
        let json = self.eval_rule_on(jurisdiction, "decision", &input.to_rego_input())?;
        PolicyDecision::from_rego(&json)
    }
}

/// A small wrapper so regorus errors (which are not `std::error::Error`) can be
/// boxed into our error type.
#[derive(Debug)]
struct RegoError(String);

impl std::fmt::Display for RegoError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl std::error::Error for RegoError {}

#[cfg(test)]
mod tests {
    use super::*;

    fn engine() -> RegoPolicyEngine {
        RegoPolicyEngine::embedded().expect("embedded bundles load")
    }

    fn input(from: Jurisdiction, to: Jurisdiction) -> PolicyInput {
        let mut i = PolicyInput::new(from);
        i.destination_jurisdiction = Some(to);
        i
    }

    #[test]
    fn loads_ng_bundle() {
        assert!(engine().loaded().contains(&Jurisdiction::NG));
    }

    #[test]
    fn domestic_processing_allowed() {
        let d = engine()
            .evaluate(&input(Jurisdiction::NG, Jurisdiction::NG))
            .unwrap();
        assert_eq!(d, PolicyDecision::Allow);
    }

    #[test]
    fn transfer_without_basis_blocked() {
        let d = engine()
            .evaluate(&input(Jurisdiction::NG, Jurisdiction::KE))
            .unwrap();
        assert!(d.is_blocking(), "got {d:?}");
    }

    #[test]
    fn transfer_from_kenya_to_malabo_ratifier_allowed() {
        // Kenya treats Malabo ratifiers as offering appropriate safeguards, and
        // Ghana has ratified Malabo.
        let d = engine()
            .evaluate(&input(Jurisdiction::KE, Jurisdiction::GH))
            .unwrap();
        assert_eq!(d, PolicyDecision::Allow);
    }

    #[test]
    fn nigeria_has_no_automatic_adequate_destination() {
        // Nigeria has published no adequacy list, so even a transfer to a
        // Malabo ratifier needs an established basis.
        let d = engine()
            .evaluate(&input(Jurisdiction::NG, Jurisdiction::GH))
            .unwrap();
        assert!(d.is_blocking(), "got {d:?}");
    }

    #[test]
    fn transfer_with_consent_allowed() {
        let mut i = input(Jurisdiction::NG, Jurisdiction::KE);
        i.consent_documented = true;
        assert_eq!(engine().evaluate(&i).unwrap(), PolicyDecision::Allow);
    }

    #[test]
    fn special_category_with_consent_redacts() {
        // Kenya -> Ghana (a Malabo ratifier) with special-category data and no
        // basis must redact rather than send it in the clear.
        let mut i = input(Jurisdiction::KE, Jurisdiction::GH);
        i.contains_special_category = true;
        let d = engine().evaluate(&i).unwrap();
        assert!(
            matches!(d, PolicyDecision::RedactThenAllow { .. }),
            "got {d:?}"
        );
    }

    #[test]
    fn aml_flags_at_threshold() {
        let flags = engine()
            .evaluate_aml(Jurisdiction::NG, 11_000_000.0)
            .unwrap();
        assert!(!flags.is_empty());
    }

    #[test]
    fn aml_quiet_below_threshold() {
        let flags = engine().evaluate_aml(Jurisdiction::NG, 1_000.0).unwrap();
        assert!(flags.is_empty());
    }

    /// The CTR lines are NGN 5m (individual) and NGN 10m (corporate): a 7m
    /// transfer fires only the individual line, not the corporate one.
    #[test]
    fn aml_splits_individual_and_corporate_thresholds() {
        let flags = engine()
            .evaluate_aml(Jurisdiction::NG, 7_000_000.0)
            .unwrap();
        assert_eq!(flags.len(), 1, "7m should fire exactly one line: {flags:?}");
        assert!(flags[0].contains("individual"), "got {flags:?}");
    }
}
