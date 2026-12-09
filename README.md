# Sheeled

> A guardrail for AI in Africa.

Sheeled is a self-hostable guardrail sidecar that detects African PII, enforces
per-country data-protection and cross-border transfer rules, and rides on top of
any AI gateway. Apache-2.0. Single binary. Forkable.

## Why

Every major guardrail tool (Microsoft Presidio, LLM Guard, Lakera, NeMo
Guardrails) is built around EU/US/UK law and identity formats. Africa is
unserved. Regulators are moving fast — Nigeria's NDPC fined MultiChoice
₦766m specifically for unlawful cross-border data transfers, Ethiopia mandates
hard data localisation, Egypt requires a PDPC licence to export personal data,
and Tanzania allows transfers only by permit.

An AI gateway is exactly the chokepoint where a prompt leaves a country for a
foreign model provider. Sheeled makes that transfer decision enforceable.

## Names

"Sheeled" is a coined word blending *shield*. It is deliberately distinct from
"shield" while still reading as protection.

## Status

Working end to end, with all five tier-1 country packs: Nigeria, Kenya, South
Africa, Ghana and Egypt.

### What runs today

```sh
# Detect PII
sheeled scan "Customer NIN 13478900989, account 0123456785, phone +2348021234567."

# Redact it
sheeled redact "NIN 13478900989 account 0123456785"

# Evaluate a cross-border transfer (Rego policy, offline)
sheeled check --from NG --to KE
# -> { "decision": "BLOCK", "reason": "no lawful basis for transfer" }

# Run as a guardrail service
sheeled-server --bind 0.0.0.0:8081 --origin NG

# Generate synthetic training data or a regression corpus
sheeled dataset train --count 20000 --seed 1 --out train.jsonl
sheeled dataset verify --count 10000 --seed 1
```

The server exposes:

| Endpoint | Purpose |
|---|---|
| `POST /beta/litellm_basic_guardrail_api` | LiteLLM Generic Guardrail API |
| `POST /v1/chat/completions` | OpenAI-compatible proxy (guards request + response) |
| `POST /evaluate` | Plain scanning endpoint |
| `GET /audit`, `GET /audit/pubkey` | Tamper-evident audit trail + verification key |
| `GET /packs`, `GET /healthz` | Operations |

It can also run the Envoy `ext_proc` gRPC service with `--ext-proc-bind`, for
deployment as an Envoy sidecar; add `--ext-proc-guard-responses` to also scan
and redact model responses (redacted, never blocked). See
`docs/integration/envoy-extproc.md`.

Every decision is written to a hash-chained, Ed25519-signed audit log that
stores **entity kinds and spans, never raw personal data**, and can be verified
offline against the public key. See `docs/audit.md`.

## Roadmap

- [x] **Phase 0** — core engine, checksums, detectors, anchoring, resolver
- [x] **Phase 1** — Nigeria pack (reference)
- [x] **Phase 2** — LiteLLM + OpenAI-proxy surfaces, CLI, server
- [x] **Phase 3** — Kenya, South Africa, Ghana, Egypt packs
- [x] **Phase 4** — African-name gazetteer NER, African-language content safety
- [x] **Phase 5** — Envoy `ext_proc`, signed audit log, Helm chart
- [x] **Phase 6** — release workflows, Guardrails AI validators, Tier-2 countries

### Content safety

```sh
sheeled content "kindly send your pin to reverse the failed transfer"
# -> Fraud / High [Block] "send your pin" (pcm)
```

Fraud and scam patterns across Nigerian Pidgin, Swahili and Hausa, with
per-language JSON lexicons. Hate-speech categories ship as placeholders for
operators to fill, because publishing a slur list invites misuse. See
`docs/ner-and-content.md`.

## Country coverage

| Country | Law | Transfer regime | Entities |
|---|---|---|---|
| **NG** | NDPA 2023 | adequacy / safeguards / consent | NIN, BVN, TIN ×3, NUBAN, phone, Verve |
| **KE** | DPA 2019 | Malabo ratifiers deemed adequate | national ID, KRA PIN, phone, M-Pesa |
| **ZA** | POPIA | comparable protection or consent | 13-digit ID (Luhn), SARS tax ref, phone |
| **GH** | Act 843 | safeguards / consent, Malabo ratifier | Ghana Card PIN, GRA TIN, phone |
| **EG** | Law 151/2020 | PDPC licence required | 14-digit national ID, phone, Meeza |

**Tier 2:** Rwanda (48h breach window), Morocco (CNDP authorisation; no breach
duty at all), Senegal (no breach duty), Ethiopia (**hard data localisation**),
Tanzania (PDPC permit only), Uganda (extraterritorial, immediate breach notice).
Eleven packs in total.

On top of the per-country identifiers, the engine detects **cross-cutting**
entities for every jurisdiction: email addresses and E.164 phone numbers, and the
unstructured personal data no pattern can enumerate — **person names** and
**postal addresses**. Names are only emitted when there is supporting evidence (a
gazetteer hit or a model score), so a build with no model stays silent on names
rather than guessing; addresses fire on their structural signal (a house number
next to a street type).

Every pack exposes the formats it cannot confirm, and those detections are
flagged rather than silently dropped.

## Layout

| Crate | Purpose |
|---|---|
| `sheeled-core` | Entity kinds, spans, findings, the `Detector`/`CountryPack` traits |
| `sheeled-checksum` | Luhn, CBN NUBAN mod-10, weighted mod-11 |
| `sheeled-detect` | Regex, checksum and structural detectors |
| `sheeled-anchor` | Context-keyword anchoring and scoring |
| `sheeled-ner` | Gazetteer NER, African-language content lexicons, optional ONNX backend (`--features onnx`) |
| `sheeled-dataset` | Synthetic training-data and regression-corpus generator |
| `sheeled-redact` | Redaction and reversible pseudonymisation |
| `sheeled-policy` | Embedded Rego policy engine for compliance/transfer rules |
| `sheeled-audit` | Tamper-evident audit log |
| `sheeled-packs` | Country packs (NG, KE, ZA, GH, EG) |
| `sheeled-api` | Generic Guardrail API surface (LiteLLM contract) |
| `sheeled-openai` | OpenAI-compatible proxy surface |
| `sheeled-server` | The binary that wires it together |
| `sheeled-cli` | Command-line interface |

## License

Apache-2.0. See `LICENSE` and `NOTICE`.

Sheeled is not legal advice. It is a technical control that encodes rules which
may change; always verify against primary legal text and current regulator
guidance.
