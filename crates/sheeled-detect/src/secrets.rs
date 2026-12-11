//! Detectors for credentials and secrets.
//!
//! The other half of what leaks through an AI gateway. An engineer pastes a
//! config, a notebook, a `.env`, or a stack trace and a live credential goes to
//! a third-party model — a leak that is immediate, irreversible, and cheap for
//! an attacker to use. Unlike a name, a secret has a **format**: a recognisable
//! prefix and shape. So these fire on format, with no context and no model.
//!
//! ## Precision over recall, deliberately
//!
//! A false positive here blocks a legitimate request, so every rule is anchored
//! to a real vendor prefix or an unambiguous structure. Where a pattern admits
//! junk (a bare 40-char hex string is as likely a git SHA as a key), it is
//! **not** included — the cost of missing an unusual key is a redacted
//! credential, the cost of a false positive is a broken build.

use crate::regex_detector::{RegexDetector, RegexRule};
use sheeled_core::EntityKind;

// --- Vendor API keys (prefix-anchored) ------------------------------------
//
// Each prefix is a vendor's own, so the match is unambiguous. The bodies are
// length-bounded rather than fixed, because vendors change them.

/// OpenAI / Anthropic-style `sk-...` keys (sk-, sk-proj-, sk-ant-, sk-or-v1-).
pub const API_KEY_SK: &str = r"\bsk-(?:proj-|ant-|or-v1-|live-|test-)?[A-Za-z0-9_\-]{16,}";
/// Stripe API keys: `sk_`/`pk_` (full-access and publishable) and `rk_`
/// (restricted). All are `{prefix}_{live|test}_{body}`.
///
/// `rk_` matters most here: Stripe's own guidance is that restricted keys are
/// the type to give to an AI agent, so they are the likeliest Stripe credential
/// to end up in a prompt. They are scoped, not harmless — Stripe says to treat
/// them "with the same caution as secret API keys".
pub const API_KEY_STRIPE: &str = r"\b[spr]k_(?:live|test)_[A-Za-z0-9]{16,}";
/// GitHub tokens: ghp_, gho_, ghu_, ghs_, ghr_.
pub const API_KEY_GITHUB: &str = r"\bgh[pousr]_[A-Za-z0-9]{36,}";
/// GitLab personal access token.
pub const API_KEY_GITLAB: &str = r"\bglpat-[A-Za-z0-9_\-]{20,}";
/// Slack tokens: xoxb-, xoxp-, xoxa-, xoxr-, xoxs-.
pub const API_KEY_SLACK: &str = r"\bxox[abprs]-[A-Za-z0-9-]{10,}";
/// Google API keys.
pub const API_KEY_GOOGLE: &str = r"\bAIza[0-9A-Za-z_\-]{35}\b";
/// npm tokens.
pub const API_KEY_NPM: &str = r"\bnpm_[A-Za-z0-9]{36}\b";
/// Hugging Face tokens.
pub const API_KEY_HF: &str = r"\bhf_[A-Za-z0-9]{34,}\b";

// --- Cloud access keys -----------------------------------------------------

/// AWS access key ID (starts AKIA/ASIA/AGPA/AIDA/AROA/ANPA/ANVA).
pub const AWS_ACCESS_KEY: &str = r"\b(?:AKIA|ASIA|AGPA|AIDA|AROA|ANPA|ANVA)[0-9A-Z]{16}\b";

// --- Structured secrets ----------------------------------------------------

/// A PEM private key header — the first line is enough to flag the block.
pub const PRIVATE_KEY_PEM: &str =
    r"-----BEGIN (?:RSA |EC |DSA |OPENSSH |PGP |ENCRYPTED )?PRIVATE KEY-----";

/// A connection string with an inline password:
/// `scheme://user:password@host`. Covers postgres, mysql, mongodb(+srv),
/// redis, amqp, mssql and friends. The password group is what matters.
pub const CONNECTION_STRING: &str = r"\b(?:postgres(?:ql)?|mysql|mongodb(?:\+srv)?|redis|rediss|amqp|amqps|mssql|sqlserver|clickhouse|kafka)://[^\s:@/]+:[^\s@/]+@[^\s/]+";

/// A JSON Web Token: three base64url segments, the first decoding to a `{"alg"`.
///
/// Matched on shape (`eyJ...` header, two dots, two more segments). The `eyJ`
/// prefix is the base64 of `{"`, which every JWT header begins with.
pub const JWT: &str = r"\beyJ[A-Za-z0-9_\-]{10,}\.eyJ[A-Za-z0-9_\-]{10,}\.[A-Za-z0-9_\-]{10,}";

// --- Generic ---------------------------------------------------------------

/// A `password = "..."` / `api_key: "..."` assignment, keyed on the *label*.
///
/// This is the pragmatic catch-all for secrets with no vendor prefix. The
/// pattern is arranged so the **whole match is the secret value** (the engine
/// reports the full match, not a capture group), which is what should be
/// redacted: a lookbehind-free approach would have to include the label, so the
/// value is matched directly after a keyed separator.
///
/// A lookbehind is avoided for portability; instead the leading quote-or-space
/// and the keyed separator are consumed, and the value is the remainder. A
/// false positive is bounded by the 12-char minimum and the required key word.
pub const GENERIC_ASSIGNMENT: &str = r#"(?i)(?:password|passwd|pwd|secret|api[_-]?key|apikey|access[_-]?token|auth[_-]?token|client[_-]?secret|private[_-]?key|bearer)["']?\s*[:=]\s*["']?[A-Za-z0-9+/_\-\.]{12,}"#;

/// The secrets detector: credentials found on format, with no context needed.
pub fn detector() -> RegexDetector {
    RegexDetector::new(
        "secrets",
        vec![
            // Order matters for overlap: specific prefixes first, so `sk-proj-`
            // wins over the generic `sk-` rule at the same span.
            RegexRule::new(EntityKind::ApiKey, "api_key_sk", API_KEY_SK),
            RegexRule::new(EntityKind::ApiKey, "api_key_stripe", API_KEY_STRIPE),
            RegexRule::new(EntityKind::ApiKey, "api_key_github", API_KEY_GITHUB),
            RegexRule::new(EntityKind::ApiKey, "api_key_gitlab", API_KEY_GITLAB),
            RegexRule::new(EntityKind::ApiKey, "api_key_slack", API_KEY_SLACK),
            RegexRule::new(EntityKind::ApiKey, "api_key_google", API_KEY_GOOGLE),
            RegexRule::new(EntityKind::ApiKey, "api_key_npm", API_KEY_NPM),
            RegexRule::new(EntityKind::ApiKey, "api_key_hf", API_KEY_HF),
            RegexRule::new(EntityKind::CloudAccessKey, "aws_access_key", AWS_ACCESS_KEY),
            RegexRule::new(EntityKind::PrivateKey, "private_key_pem", PRIVATE_KEY_PEM),
            RegexRule::new(
                EntityKind::ConnectionString,
                "connection_string",
                CONNECTION_STRING,
            ),
            RegexRule::new(EntityKind::JsonWebToken, "jwt", JWT),
            RegexRule::new(
                EntityKind::GenericSecret,
                "generic_assignment",
                GENERIC_ASSIGNMENT,
            ),
        ],
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use sheeled_core::Detector;

    fn kinds(text: &str) -> Vec<&'static str> {
        detector()
            .scan(text)
            .iter()
            .map(|c| c.entity.label())
            .collect()
    }

    #[test]
    fn finds_openai_style_keys() {
        assert!(kinds("OPENAI_API_KEY=sk-proj-FAKE-for-tests-only-not-real").contains(&"API_KEY"));
        // Synthetic OpenRouter-shaped value. Deliberately NOT a plausible key:
        // GitHub's secret scanner flags long `sk-or-v1-` runs, so this uses a
        // short, clearly-fake body. Only the prefix shape is under test.
        assert!(kinds("key sk-or-v1-FAKE-FOR-TEST-ONLY").contains(&"API_KEY"));
    }

    #[test]
    fn finds_github_and_npm_tokens() {
        assert!(kinds("ghp_16C7e42F292c6912E7710c838347Ae178B4a").contains(&"API_KEY"));
        // Synthetic npm-shaped token (all zeros). NOT a real one.
        assert!(kinds("npm_000000000000000000000000000000000000").contains(&"API_KEY"));
    }

    #[test]
    fn finds_all_stripe_key_prefixes() {
        // Synthetic bodies — the prefix shape is what is under test.
        let body = "A".repeat(24);
        for prefix in [
            "sk_live", "sk_test", "pk_live", "pk_test", "rk_live", "rk_test",
        ] {
            let key = format!("{prefix}_{body}");
            assert!(
                kinds(&key).contains(&"API_KEY"),
                "{prefix}_ keys must be detected",
            );
        }
    }

    #[test]
    fn stripe_rule_does_not_catch_unrelated_underscore_words() {
        // Guards the widened `[spr]k_` alternation against matching prose.
        assert!(kinds("the risk_live_stream is healthy").is_empty());
        assert!(kinds("disk_test_harness ran").is_empty());
    }

    #[test]
    fn finds_an_aws_access_key() {
        assert!(kinds("AKIAIOSFODNN7EXAMPLE").contains(&"CLOUD_ACCESS_KEY"));
    }

    #[test]
    fn finds_a_private_key_block() {
        assert!(kinds("-----BEGIN RSA PRIVATE KEY-----").contains(&"PRIVATE_KEY"));
        assert!(kinds("-----BEGIN OPENSSH PRIVATE KEY-----").contains(&"PRIVATE_KEY"));
    }

    #[test]
    fn finds_a_connection_string_with_a_password() {
        let found = kinds("postgres://admin:hunter2@db.internal:5432/prod");
        assert!(found.contains(&"CONNECTION_STRING"), "{found:?}");
    }

    #[test]
    fn finds_a_jwt() {
        let jwt = "eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9.eyJzdWIiOiIxMjM0NTY3ODkwIn0.dozjgNryP4J3jVmNHl0w5N_XgL0n3I9PlFUP0THsR8U";
        assert!(kinds(jwt).contains(&"JWT"));
    }

    #[test]
    fn finds_a_generic_assignment() {
        assert!(kinds(r#"password = "correct-horse-battery-staple""#).contains(&"SECRET"));
    }

    #[test]
    fn does_not_flag_ordinary_prose() {
        // A bare 40-hex git SHA, a normal sentence, and a version string must
        // not match — the whole point of the prefix anchoring.
        assert!(kinds("commit 3f2a9c1e7b4d8a6f0c5e2b9d4a7f1c3e8b6d0a2f").is_empty());
        assert!(kinds("the quarterly report is ready for review").is_empty());
        assert!(kinds("version 1.2.3 released on 2026-01-01").is_empty());
    }

    #[test]
    fn does_not_flag_a_connection_string_without_a_password() {
        assert!(kinds("postgres://db.internal:5432/prod").is_empty());
    }
}
