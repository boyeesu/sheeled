# Audit log

Sheeled's audit trail answers one question: *what did the guardrail decide, and
can you prove it has not been edited?* It deliberately cannot answer "what did
the user actually say".

## What a record contains

```json
{
  "seq": 0,
  "ts_ms": 1796675258124,
  "request_id": "req-abc-123",
  "decision": "BLOCK",
  "reason": "African personal data was detected",
  "findings": [{"entity": "NG_NIN", "start": 13, "end": 24, "confidence": "medium"}],
  "prev_hash": "",
  "hash": "fdf6898d...",
  "signature": "4f232e2e..."
}
```

`decision` is one of `ALLOW`, `BLOCK` or `REDACTED`: nothing was found, something
was found and the payload was rejected, or something was found and redacted
before forwarding. The record carries no jurisdiction and no destination,
because the decision does not depend on either.

Note what is **not** there: the matched value. A record stores the entity kind
and the span, never the NIN, account number or phone number itself. This is a
design constraint, not an oversight — the audit trail must never become a store
of personal data.

## How integrity works

1. **Hash chain.** `hash` is a SHA-256 over every field except `hash` and
   `signature`, including `prev_hash`. Removing, reordering or editing a record
   breaks the chain.
2. **Ed25519 signature.** Each record's hash is signed. Forging a record needs
   the private key; verifying one needs only the public key.

## Verifying

```
GET /audit          # the records, one JSON object per line
GET /audit/pubkey   # the Ed25519 public key, hex
```

An auditor with those two things can verify the whole chain offline. In Rust:

```rust
sheeled_audit::verify_chain(&records, &public_key)?;
```

## Tests that prove it

The crate's tests cover the cases that matter:

- an intact chain verifies;
- mutating a record's decision after the fact is caught (`Mutated`);
- deleting a record from the middle is caught (`BrokenChain`);
- a record signed with a different key is rejected (`BadSignature`);
- **an exported record never contains the raw matched value**.

## Key management

`AuditLog::new()` generates an ephemeral key, which is fine for a single process
but means the log cannot be verified across restarts. A production deployment
should persist the key (`AuditLog::with_key`, `key_from_bytes`) or hold it in an
HSM. Exporting the public key at the start of a logging period is what lets an
auditor check records later.
