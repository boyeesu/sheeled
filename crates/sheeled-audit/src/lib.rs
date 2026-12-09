//! Tamper-evident audit logging.
//!
//! Sheeled's audit trail answers one question: *what did the guardrail decide,
//! and can you prove it has not been edited?* It is deliberately built so it
//! **cannot** answer "what did the user actually say" — an audit record stores
//! entity kinds, spans and decisions, never raw personal data.
//!
//! Two mechanisms give it integrity:
//!
//! 1. A **hash chain**: each record commits to the previous record's hash, so
//!    removing or reordering a record breaks the chain.
//! 2. An **Ed25519 signature** over each record hash, so a record cannot be
//!    forged without the private key, and the log can be verified offline by
//!    someone who only holds the public key.

use ed25519_dalek::{Signature, Signer, SigningKey, Verifier, VerifyingKey};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use thiserror::Error;

/// Reasons an audit operation can fail.
#[derive(Debug, Error)]
pub enum AuditError {
    #[error("audit record serialization failed: {0}")]
    Serialize(String),
    #[error("signature did not verify")]
    BadSignature,
    #[error("hash chain is broken at record {0}")]
    BrokenChain(usize),
    #[error("record {0} was mutated after signing")]
    Mutated(usize),
}

/// What kind of decision a record captures.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum DecisionKind {
    Allow,
    Block,
    RedactThenAllow,
    Flag,
}

/// A single finding, reduced to what is safe to persist: no raw value.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct AuditFinding {
    pub entity: String,
    pub start: usize,
    pub end: usize,
    pub confidence: String,
}

/// The payload of one audit record. Note the absence of any raw text.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct AuditRecord {
    /// Monotonic sequence number.
    pub seq: u64,
    /// Unix millis.
    pub ts_ms: u64,
    /// A request id, so a record can be tied to a call without the content.
    pub request_id: String,
    /// Origin jurisdiction, e.g. "NG".
    pub jurisdiction: String,
    /// Destination jurisdiction, if a transfer was evaluated.
    pub destination: Option<String>,
    pub decision: DecisionKind,
    /// A short reason for a block.
    pub reason: Option<String>,
    pub findings: Vec<AuditFinding>,
    /// The previous record's hash, hex. Empty for the first record.
    pub prev_hash: String,
    /// This record's hash, hex. Covers every prior field.
    pub hash: String,
    /// Ed25519 signature over `hash`, hex.
    pub signature: String,
}

/// The inputs to [`AuditLog::append`].
///
/// Grouping them keeps the call site readable and the sequence number, hash and
/// signature out of the caller's hands (they are computed by the log).
#[derive(Clone, Debug)]
pub struct AuditEntry {
    pub request_id: String,
    pub jurisdiction: String,
    pub destination: Option<String>,
    pub decision: DecisionKind,
    pub reason: Option<String>,
    pub findings: Vec<AuditFinding>,
    pub ts_ms: u64,
}

/// An append-only, tamper-evident audit log.
pub struct AuditLog {
    key: SigningKey,
    records: Vec<AuditRecord>,
    last_hash: String,
}

impl AuditLog {
    /// A log with a freshly generated signing key.
    ///
    /// A real deployment persists the key (or uses an HSM); this constructor is
    /// for tests and ephemeral runs.
    pub fn new() -> Self {
        let mut csprng = rand::rngs::OsRng;
        let key = SigningKey::generate(&mut csprng);
        Self::with_key(key)
    }

    /// A log with a caller-supplied signing key.
    pub fn with_key(key: SigningKey) -> Self {
        Self {
            key,
            records: Vec::new(),
            last_hash: String::new(),
        }
    }

    /// Load a signing key from 32 raw bytes.
    pub fn key_from_bytes(bytes: &[u8; 32]) -> SigningKey {
        SigningKey::from_bytes(bytes)
    }

    /// The verifying key, shareable with anyone who must check the log.
    pub fn verifying_key(&self) -> VerifyingKey {
        self.key.verifying_key()
    }

    /// Append a record. The hash and signature are computed here, so a caller
    /// cannot forge them.
    pub fn append(&mut self, entry: AuditEntry) -> &AuditRecord {
        let seq = self.records.len() as u64;
        let prev_hash = self.last_hash.clone();

        let mut record = AuditRecord {
            seq,
            ts_ms: entry.ts_ms,
            request_id: entry.request_id,
            jurisdiction: entry.jurisdiction,
            destination: entry.destination,
            decision: entry.decision,
            reason: entry.reason,
            findings: entry.findings,
            prev_hash,
            hash: String::new(),
            signature: String::new(),
        };

        let hash = compute_hash(&record).expect("record is serializable");
        let signature = self.key.sign(hash.as_bytes());
        record.hash = hash;
        record.signature = hex_encode(&signature.to_bytes());

        self.last_hash = record.hash.clone();
        self.records.push(record);
        self.records.last().expect("just pushed")
    }

    pub fn records(&self) -> &[AuditRecord] {
        &self.records
    }

    pub fn len(&self) -> usize {
        self.records.len()
    }

    pub fn is_empty(&self) -> bool {
        self.records.is_empty()
    }

    /// The current chain head hash.
    pub fn head(&self) -> &str {
        &self.last_hash
    }

    /// Verify the whole chain against this log's own key.
    pub fn verify(&self) -> Result<(), AuditError> {
        let key = self.verifying_key();
        verify_chain(&self.records, &key)
    }

    /// Verify the chain using a supplied public key. This is what an external
    /// auditor runs, holding only the public key and the exported records.
    pub fn verify_with(&self, key: &VerifyingKey) -> Result<(), AuditError> {
        verify_chain(&self.records, key)
    }

    /// Export the records as JSON lines, for handing to an auditor.
    pub fn to_jsonl(&self) -> Result<String, AuditError> {
        let mut out = String::new();
        for r in &self.records {
            let line =
                serde_json::to_string(r).map_err(|e| AuditError::Serialize(e.to_string()))?;
            out.push_str(&line);
            out.push('\n');
        }
        Ok(out)
    }
}

impl Default for AuditLog {
    fn default() -> Self {
        Self::new()
    }
}

/// Verify a standalone slice of records against a public key.
///
/// Checks, in order: the chain links, that each record's stored hash matches a
/// recomputation over its contents (so a mutated field is caught), and that the
/// signature is valid for the stated public key.
pub fn verify_chain(records: &[AuditRecord], key: &VerifyingKey) -> Result<(), AuditError> {
    let mut prev = String::new();
    for (i, r) in records.iter().enumerate() {
        if r.prev_hash != prev {
            return Err(AuditError::BrokenChain(i));
        }
        let recomputed = compute_hash(r)?;
        if recomputed != r.hash {
            return Err(AuditError::Mutated(i));
        }
        let sig_bytes = hex_decode(&r.signature).ok_or(AuditError::BadSignature)?;
        let sig_arr: [u8; 64] = sig_bytes.try_into().map_err(|_| AuditError::BadSignature)?;
        let sig = Signature::from_bytes(&sig_arr);
        key.verify(r.hash.as_bytes(), &sig)
            .map_err(|_| AuditError::BadSignature)?;
        prev = r.hash.clone();
    }
    Ok(())
}

/// Hash every field except `hash` and `signature`, so the hash covers content
/// and position but is not self-referential.
fn compute_hash(r: &AuditRecord) -> Result<String, AuditError> {
    let mut clone = r.clone();
    clone.hash = String::new();
    clone.signature = String::new();
    let bytes = serde_json::to_vec(&clone).map_err(|e| AuditError::Serialize(e.to_string()))?;
    let mut hasher = Sha256::new();
    hasher.update(&bytes);
    Ok(hex_encode(&hasher.finalize()))
}

fn hex_encode(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        s.push_str(&format!("{b:02x}"));
    }
    s
}

fn hex_decode(s: &str) -> Option<Vec<u8>> {
    if !s.len().is_multiple_of(2) {
        return None;
    }
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).ok())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn append_one(log: &mut AuditLog) {
        log.append(AuditEntry {
            request_id: "req-1".to_string(),
            jurisdiction: "NG".to_string(),
            destination: Some("KE".to_string()),
            decision: DecisionKind::Block,
            reason: Some("no lawful basis".to_string()),
            findings: vec![AuditFinding {
                entity: "NG_NIN".to_string(),
                start: 13,
                end: 24,
                confidence: "medium".to_string(),
            }],
            ts_ms: 1_700_000_000_000,
        });
    }

    #[test]
    fn appends_and_signs() {
        let mut log = AuditLog::new();
        append_one(&mut log);
        assert_eq!(log.len(), 1);
        assert!(!log.head().is_empty());
        assert!(!log.records()[0].signature.is_empty());
    }

    #[test]
    fn intact_chain_verifies() {
        let mut log = AuditLog::new();
        append_one(&mut log);
        append_one(&mut log);
        append_one(&mut log);
        assert!(log.verify().is_ok());
    }

    #[test]
    fn chain_links_to_previous() {
        let mut log = AuditLog::new();
        append_one(&mut log);
        append_one(&mut log);
        assert_eq!(log.records()[1].prev_hash, log.records()[0].hash);
    }

    #[test]
    fn tampering_with_a_record_is_detected() {
        let mut log = AuditLog::new();
        append_one(&mut log);
        append_one(&mut log);
        log.records[0].decision = DecisionKind::Allow;
        match log.verify() {
            Err(AuditError::Mutated(0)) => {}
            other => panic!("expected Mutated(0), got {other:?}"),
        }
    }

    #[test]
    fn removing_a_record_breaks_the_chain() {
        let mut log = AuditLog::new();
        append_one(&mut log);
        append_one(&mut log);
        append_one(&mut log);
        let mut records = log.records().to_vec();
        records.remove(1);
        match verify_chain(&records, &log.verifying_key()) {
            Err(AuditError::BrokenChain(1)) => {}
            other => panic!("expected BrokenChain(1), got {other:?}"),
        }
    }

    #[test]
    fn wrong_key_fails_verification() {
        let mut log = AuditLog::new();
        append_one(&mut log);
        let other = AuditLog::new();
        assert!(matches!(
            log.verify_with(&other.verifying_key()),
            Err(AuditError::BadSignature)
        ));
    }

    #[test]
    fn exports_as_jsonl() {
        let mut log = AuditLog::new();
        append_one(&mut log);
        let jsonl = log.to_jsonl().unwrap();
        assert!(jsonl.contains("\"decision\":\"BLOCK\""));
        assert_eq!(jsonl.lines().count(), 1);
    }

    #[test]
    fn a_record_never_contains_raw_pii_fields() {
        let mut log = AuditLog::new();
        append_one(&mut log);
        let jsonl = log.to_jsonl().unwrap();
        assert!(jsonl.contains("NG_NIN"));
        assert!(!jsonl.contains("13478900989"));
    }
}
