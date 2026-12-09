//! Compliance and cross-border transfer policy.
//!
//! Policy is expressed in **Rego** (the Open Policy Agent language) and
//! evaluated by an embedded OPA interpreter (`regorus`). This means:
//!
//! - Rules are reviewable by non-Rust contributors, including compliance teams.
//! - Sheeled is interoperable with existing OPA policy packs.
//! - The same decision logic runs offline, inside the customer's boundary.
//!
//! A bundle lives under `policies/<jurisdiction>/` and exposes a `decision`
//! object of the shape `{ "decision": "...", "reason": "...", ... }`.

use serde::{Deserialize, Serialize};
use sheeled_core::Jurisdiction;

mod errors;
mod rego;

pub use errors::PolicyError;
pub use rego::{RegoPolicyEngine, EMBEDDED};

/// The structured input a policy decision is made from.
///
/// This is serialized to JSON and handed to Rego as `input`.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PolicyInput {
    /// Where the data is being processed from, or its origin (ISO alpha-2).
    pub jurisdiction: Jurisdiction,
    /// Where it would be sent, if anywhere.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub destination_jurisdiction: Option<Jurisdiction>,
    /// The legal basis claimed for the transfer, if any.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub legal_basis: Option<String>,
    /// Whether documented consent exists.
    pub consent_documented: bool,
    /// Entity kinds detected in the payload (by label).
    pub entities_present: Vec<String>,
    /// Whether any special-category data is present.
    pub contains_special_category: bool,
    /// Entities that may be redacted if a transfer is otherwise permitted.
    pub redactable: Vec<String>,
    /// A monetary amount, where relevant (for AML thresholds).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub amount: Option<f64>,
}

impl PolicyInput {
    pub fn new(jurisdiction: Jurisdiction) -> Self {
        Self {
            jurisdiction,
            destination_jurisdiction: None,
            legal_basis: None,
            consent_documented: false,
            entities_present: Vec::new(),
            contains_special_category: false,
            redactable: default_redactable(),
            amount: None,
        }
    }

    /// Flatten to the JSON shape the Rego bundles expect.
    pub fn to_rego_input(&self) -> serde_json::Value {
        serde_json::json!({
            "jurisdiction": self.jurisdiction.code(),
            "destination": self.destination_jurisdiction.map(|d| d.code()),
            "legal_basis": self.legal_basis,
            "consent_documented": self.consent_documented,
            "entities_present": self.entities_present,
            "contains_special_category": self.contains_special_category,
            "redactable": self.redactable,
            "amount": self.amount,
        })
    }
}

/// Entity labels redacted by default when a transfer is permitted but the data
/// is sensitive.
pub fn default_redactable() -> Vec<String> {
    vec![
        "NG_NIN".to_string(),
        "NG_BVN".to_string(),
        "NG_NUBAN".to_string(),
        "PAYMENT_CARD".to_string(),
        "PERSON".to_string(),
        "ADDRESS".to_string(),
        "EMAIL_ADDRESS".to_string(),
        "PHONE_NUMBER".to_string(),
    ]
}

/// What a policy decided.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "decision", rename_all = "SCREAMING_SNAKE_CASE")]
pub enum PolicyDecision {
    Allow,
    Block {
        #[serde(default)]
        reason: String,
    },
    RedactThenAllow {
        #[serde(default)]
        entities: Vec<String>,
    },
    Reroute {
        to: Jurisdiction,
        reason: String,
    },
    Flag {
        reason: String,
    },
}

impl PolicyDecision {
    pub fn is_blocking(&self) -> bool {
        matches!(self, PolicyDecision::Block { .. })
    }

    /// Parse the decision object returned by a Rego bundle.
    pub fn from_rego(value: &serde_json::Value) -> Result<Self, PolicyError> {
        let obj = value
            .as_object()
            .ok_or_else(|| PolicyError::Malformed("decision is not an object".into()))?;
        let kind = obj
            .get("decision")
            .and_then(|v| v.as_str())
            .ok_or_else(|| PolicyError::Malformed("missing `decision` field".into()))?;

        Ok(match kind {
            "ALLOW" => PolicyDecision::Allow,
            "BLOCK" => PolicyDecision::Block {
                reason: obj
                    .get("reason")
                    .and_then(|v| v.as_str())
                    .unwrap_or("blocked by policy")
                    .to_string(),
            },
            "REDACT_THEN_ALLOW" => PolicyDecision::RedactThenAllow {
                entities: obj
                    .get("entities")
                    .and_then(|v| v.as_array())
                    .map(|a| {
                        a.iter()
                            .filter_map(|x| x.as_str().map(String::from))
                            .collect()
                    })
                    .unwrap_or_default(),
            },
            "FLAG" => PolicyDecision::Flag {
                reason: obj
                    .get("reason")
                    .and_then(|v| v.as_str())
                    .unwrap_or("flagged by policy")
                    .to_string(),
            },
            other => {
                return Err(PolicyError::Malformed(format!(
                    "unknown decision kind: {other}"
                )))
            }
        })
    }
}

/// Anything that can evaluate policy.
pub trait PolicyEngine: Send + Sync {
    fn evaluate(&self, input: &PolicyInput) -> Result<PolicyDecision, PolicyError>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rego_input_serialises() {
        let mut i = PolicyInput::new(Jurisdiction::NG);
        i.destination_jurisdiction = Some(Jurisdiction::KE);
        let v = i.to_rego_input();
        assert_eq!(v["jurisdiction"], "NG");
        assert_eq!(v["destination"], "KE");
    }

    #[test]
    fn parses_allow() {
        let v = serde_json::json!({"decision": "ALLOW", "reason": "x"});
        assert_eq!(
            PolicyDecision::from_rego(&v).unwrap(),
            PolicyDecision::Allow
        );
    }

    #[test]
    fn rejects_unknown_kind() {
        let v = serde_json::json!({"decision": "NOPE"});
        assert!(PolicyDecision::from_rego(&v).is_err());
    }
}
