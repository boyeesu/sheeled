<p align="center">
  <img src="assets/sheeled-logo.png" alt="Sheeled — a guardrail for AI in Africa" width="420">
</p>

<p align="center"><strong>A guardrail for AI in Africa.</strong></p>

<p align="center">
  Detects African PII and leaked secrets · blocks or redacts them in front of
  any AI gateway · Apache-2.0 · single binary.
</p>

<p align="center">
  <a href="https://github.com/boyeesu/sheeled/actions/workflows/ci.yml"><img alt="CI" src="https://github.com/boyeesu/sheeled/actions/workflows/ci.yml/badge.svg"></a>
  <a href="https://github.com/boyeesu/sheeled/releases"><img alt="Release" src="https://img.shields.io/github/v/release/boyeesu/sheeled?include_prereleases&sort=semver"></a>
  <a href="LICENSE"><img alt="License: Apache-2.0" src="https://img.shields.io/badge/license-Apache--2.0-blue.svg"></a>
  <a href="https://www.npmjs.com/package/sheeled"><img alt="npm" src="https://img.shields.io/npm/v/sheeled?logo=npm"></a>
  <img alt="Rust" src="https://img.shields.io/badge/rust-1.92%2B-orange?logo=rust">
  <img alt="Platforms" src="https://img.shields.io/badge/platforms-macOS%20%7C%20Linux%20%7C%20Windows-lightgrey">
  <a href="CONTRIBUTING.md"><img alt="PRs welcome" src="https://img.shields.io/badge/PRs-welcome-brightgreen.svg"></a>
</p>

---

## Why

Every major guardrail tool — Microsoft Presidio, LLM Guard, Lakera, NeMo
Guardrails — is built around EU/US/UK law and identity formats. **Africa is
unserved.** A Nigerian NIN, a Kenyan KRA PIN, a Ghana Card number or an
Ethiopian Fayda FIN has no detector in any of them, so personal data that is
ordinary in Africa passes straight through.

An AI gateway is exactly the chokepoint where a prompt leaves for a foreign
model provider — the point at which a national identifier, an account number or
a live API key most easily leaks. **Sheeled catches African personal data and
credentials at that boundary.**

## What it does

- **Detects African PII** — national IDs, tax numbers, payment identifiers and
  phone formats for eleven jurisdictions, plus cross-cutting email, phone,
  **person names** and **postal addresses**. Detection is hybrid: regex shapes,
  real **checksums** (Luhn, CBN NUBAN mod-10, weighted mod-11), context
  **anchoring**, and an optional ML NER model.
- **Detects secrets and credentials** — the other half of what leaks through an
  AI surface. API keys (`sk-`, `sk-proj-`, `sk-ant-`, Google `AIza`), cloud
  access keys (`AKIA…`), bearer and provider tokens (`ghp_`, `xoxb-`, `glpat-`,
  JWTs), private-key blocks, and database connection strings with embedded
  credentials. This is matched on **format** — the prefix and shape of a real
  credential — so it fires the same way for every country pack, in prompts,
  tool-call arguments, attachments and model responses alike. Other guardrails
  key on Western PII shapes; a `sk-proj-…` in a prompt heading for a foreign
  model provider is exactly the leak they miss.
- **Blocks, redacts, or reports** — `--enforcement block` rejects the payload
  (the default), `redact` rewrites it in place (`--mode mask | partial | remove
  | tokenize`, with reversible pseudonymisation behind `tokenize`), and
  `observe` reports the findings without acting, for a shadow rollout.
- **Fits your stack** — three surfaces with one engine behind them: an
  **OpenAI-compatible proxy**, a plain **HTTP API**, and an Envoy **`ext_proc`**
  gRPC service. Works with **LiteLLM**, Guardrails AI and any OpenAI client.
- **Says why, machine-readably** — a block is not just a refusal. It carries a
  stable `code` (`SHEELED_PII_DETECTED` or `SHEELED_SECRET_DETECTED`), the
  `entities` found, and an ordered list of `remedies`, so a gateway or agent can
  act on it instead of showing a user an opaque error.
- **Leaves an audit trail** — every decision is written to a hash-chained,
  Ed25519-signed log that stores **entity kinds and spans, never raw personal
  data**, and verifies offline against the public key.

> **Sheeled is a detection control, not legal advice.** It recognises personal
> data and credentials; acting on that recognition is your policy decision. See
> [`SECURITY.md`](SECURITY.md) for the threat model.

## Quick start

### npm (prebuilt binary, no Rust toolchain)

```sh
npm install -g sheeled            # installs `sheeled` and `sheeled-server`
# or, without installing:
npx sheeled scan "Customer NIN 13478900989"
```

### Docker

```sh
docker run -p 8081:8081 ghcr.io/boyeesu/sheeled:latest --enforcement block
```

### From source

```sh
git clone https://github.com/boyeesu/sheeled && cd sheeled
cargo build --release             # needs Rust 1.92+
./demo.sh                         # a guided tour of every surface
```

### Try it

```sh
# Detect African PII
sheeled scan "Customer NIN 13478900989, account 0123456785, phone +2348021234567."

# Detect a credential — matched on format, any country, any surface
sheeled scan "key sk-proj-AbCd1234EfGh5678IjKl9012MnOp"
# -> API_KEY [high] 0..36 — "sk-proj-AbCd1234EfGh5678IjKl9012MnOp"

# Redact it
sheeled redact "NIN 13478900989 account 0123456785"

# Scan for content-safety signals (fraud/scam patterns)
sheeled content "kindly send your pin to reverse the failed transfer"
# -> Fraud / High [Block] "send your pin" (pcm)

# Run the guardrail service
sheeled-server --bind 0.0.0.0:8081 --enforcement block
```

## Table of contents

- [Surfaces & endpoints](#surfaces--endpoints)
- [Integrations](#integrations)
- [Country coverage](#country-coverage)
- [Content safety](#content-safety)
- [Documents & identifiers detected](#documents--identifiers-detected)
- [Validation](#validation)
- [Architecture & layout](#architecture--layout)
- [Documentation](#documentation)
- [Deployment](#deployment)
- [Roadmap](#roadmap)
- [Contributing](#contributing)
- [License](#license)

## Surfaces & endpoints

`sheeled-server` exposes:

| Endpoint | Method | Purpose |
|---|---|---|
| `/beta/litellm_basic_guardrail_api` | POST | **LiteLLM** Generic Guardrail API |
| `/v1/chat/completions` | POST | **OpenAI-compatible proxy** (guards request *and* response) |
| `/evaluate` | POST | Plain scanning / decision endpoint |
| `/audit` | GET | Tamper-evident audit trail |
| `/audit/pubkey` | GET | Ed25519 public key to verify the trail offline |
| `/packs` | GET | Registered country packs and their entities |
| `/healthz` | GET | Liveness |

It can also run the **Envoy `ext_proc`** gRPC service with `--ext-proc-bind`;
add `--ext-proc-guard-responses` to scan and redact model responses (redacted,
never blocked). See [`docs/integration/envoy-extproc.md`](docs/integration/envoy-extproc.md).

`--enforcement` decides what a detection does with no further configuration:
`block` rejects the request (the default), `redact` returns the payload with the
data replaced, and `observe` reports the findings without acting.

## Integrations

| Ecosystem | How | Docs |
|---|---|---|
| **LiteLLM** | `guardrail: generic_guardrail_api`, no LiteLLM code changes | [`docs/integration/litellm.md`](docs/integration/litellm.md) |
| **OpenAI SDKs** | Point `base_url` at `/v1` — it is an OpenAI-compatible proxy | — |
| **Guardrails AI** | `SheeledAfricanPII` validator (PyPI: `sheeled-guardrails`) | [`integrations/guardrails-ai/`](integrations/guardrails-ai/README.md) |
| **Envoy** | `ext_proc` gRPC sidecar | [`docs/integration/envoy-extproc.md`](docs/integration/envoy-extproc.md) |
| **Any HTTP client** | `POST /evaluate` | — |

## Country coverage

**Tier 1** (deepest support; Nigeria is the reference pack):

| Country | Law | Entities |
|---|---|---|
| **NG** | NDPA 2023 | NIN, BVN, TIN ×3, NUBAN, phone, Verve card |
| **KE** | DPA 2019 | national ID, KRA PIN, phone, M-Pesa (paybill, till) |
| **ZA** | POPIA | 13-digit ID (Luhn), passport, SARS tax ref, phone |
| **GH** | Act 843 | Ghana Card PIN, GRA TIN, phone |
| **EG** | Law 151/2020 | 14-digit national ID, phone, Meeza |

**Tier 2:** Rwanda (16-digit national ID, phone), Morocco (CIN, phone), Senegal
(CNI, phone), Ethiopia (Fayda FIN, phone), Tanzania (NIDA, phone), Uganda
(NIN, phone).

Eleven packs in total. A pack is a country's **personal-data formats** — the
regexes, checksums and anchoring rules that recognise its identifiers. Nothing
about the law is encoded: identifying a NIN and deciding what may be done with it
are separate problems, and Sheeled only does the first.

The authoritative list for any build is `GET /packs`, which reports each pack's
entity kinds from the detectors actually loaded:

```sh
curl -s localhost:8081/packs | jq -r '.packs[] | "\(.code): \(.entities | join(", "))"'
# NG: NG_BVN, NG_NIN, NG_NUBAN, NG_PHONE, NG_TAX_ID_2026, NG_TIN_JTB, NG_TIN_NRS, NG_VERVE_CARD, PAYMENT_CARD
# KE: KE_KRA_PIN, KE_MPESA_PAYBILL, KE_MPESA_TILL, KE_NATIONAL_ID, KE_PHONE
# ...
```

## Content safety

Fraud and scam patterns across **Nigerian Pidgin (`pcm`)**, **Swahili (`sw`)** and
**Hausa (`ha`)**, with per-language JSON lexicons. Hate-speech categories ship as
placeholders for operators to fill, because publishing a slur list invites
misuse; operators can drop in their own lexicon. See
[`docs/ner-and-content.md`](docs/ner-and-content.md).

## Documents & identifiers detected

On top of the per-country identifiers, the engine detects cross-cutting entities
for every jurisdiction: **email addresses** and **E.164 phone numbers**, and the
unstructured personal data no pattern can enumerate — **person names** and
**postal addresses**.

- Names are only emitted when there is **supporting evidence** (a gazetteer hit
  or a model score), so a build with no model stays silent on names rather than
  guessing.
- Addresses fire on their structural signal (a house number next to a street
  type).
- Every pack exposes the formats it **cannot confirm**, and those detections are
  flagged low-confidence rather than silently dropped.

**Credentials** are detected separately from personal data, because they are
recognised by **format** — the literal prefix and shape a provider issues —
rather than by context. That makes them country-independent: the same rules
apply under every pack. Detected kinds include provider API keys (`sk-proj-`,
`sk-ant-`, `sk_live_`, `rk_live_` — Stripe's restricted keys, the type it
recommends giving to an agent — `AIza…`, `npm_`, `hf_`, `xox…`, `ghp_`,
`glpat-`), AWS access key IDs (`AKIA…`), JSON Web Tokens, PEM private-key
blocks, and database connection strings carrying inline credentials.
Payment-card numbers are detected too, validated by **Luhn** rather than by
prefix alone, so a random sixteen-digit reference does not fire.

Because a credential is unambiguous by shape, these rules need no context
keyword to fire — which is the point: a key pasted into a prompt heading for a
foreign model provider is caught before it is sent, not after.

The measured model numbers, and the honest limits, are in
[`docs/ner-and-content.md`](docs/ner-and-content.md) and
[`training/README.md`](training/README.md).

## Validation

The repository ships an acceptance suite of **51 scenarios**, run offline as a
**CI gate** on every push — so "all passing" is enforced, not merely recorded.
The same harness has also been exercised against nine real model providers, where
the recorded run passed **495/495** (55 scenarios on each) with no error verdict;
[`docs/validation/`](docs/validation/README.md) describes what each recorded run
covers.

![Acceptance suite results by group and model](docs/validation/scenarios.svg)

The suite covers African PII per jurisdiction, secrets and credentials,
cross-cutting unstructured data, **response-side** guarding (PII the model
returns), the near-misses that must not false-positive, and the structure of a
block. It is deliberately adversarial about *how* it fails: provider rate limits
and connection resets are retried and reported as no-verdict, never scored as a
guardrail failure.

```sh
bash tests/acceptance/ci_gateway.sh          # the offline gate: no key, no cost
```

Full method, the per-group breakdown, the latency chart, and the recorded CSVs
are in [`docs/validation/`](docs/validation/README.md).

## Architecture & layout

Detectors emit candidates with evidence; a resolver decides findings. Every
decision comes from detection — there is no policy file to review or override,
because there is no jurisdiction-dependent behaviour to encode. The NER backend
is a trait with a null, gazetteer, and optional ONNX implementation.

| Crate | Purpose |
|---|---|
| `sheeled-core` | Entity kinds, spans, findings, the `Detector`/`CountryPack` traits |
| `sheeled-checksum` | Luhn, CBN NUBAN mod-10, weighted mod-11 |
| `sheeled-detect` | Regex, checksum and structural detectors |
| `sheeled-anchor` | Context-keyword anchoring and scoring |
| `sheeled-ner` | Gazetteer NER, African-language content lexicons, optional ONNX backend (`--features onnx`) |
| `sheeled-dataset` | Synthetic training-data and regression-corpus generator |
| `sheeled-redact` | Redaction and reversible pseudonymisation |
| `sheeled-audit` | Tamper-evident audit log |
| `sheeled-packs` | Country packs (NG, KE, ZA, GH, EG, and Tier 2) |
| `sheeled-api` | Generic Guardrail API surface (LiteLLM contract) |
| `sheeled-extproc` | Envoy `ext_proc` gRPC service |
| `sheeled-server` | The binary that wires it together |
| `sheeled-cli` | Command-line interface |

See [`docs/architecture.md`](docs/architecture.md) for the full design and
[`docs/audit.md`](docs/audit.md) for the audit-log format.

## Documentation

| Doc | Contents |
|---|---|
| [`docs/architecture.md`](docs/architecture.md) | Engine design, data flow, crate responsibilities |
| [`docs/ner-and-content.md`](docs/ner-and-content.md) | NER backends, model numbers, content-safety lexicons |
| [`docs/audit.md`](docs/audit.md) | Hash-chained, signed audit trail and offline verification |
| [`docs/dataset.md`](docs/dataset.md) | Synthetic data generation and the regression corpus |
| [`docs/npm.md`](docs/npm.md) | The npm package and release pipeline |
| [`docs/validation/README.md`](docs/validation/README.md) | The acceptance suite, what it asserts, and the recorded results |
| [`docs/integration/litellm.md`](docs/integration/litellm.md) | LiteLLM Generic Guardrail setup |
| [`docs/integration/envoy-extproc.md`](docs/integration/envoy-extproc.md) | Envoy `ext_proc` deployment |
| [`training/README.md`](training/README.md) | Reproducible NER training pipeline and per-model results |
| [`africa-pii-formats.md`](africa-pii-formats.md) | Identifier formats and their sources |

## Deployment

| Target | How |
|---|---|
| **Binary** | GitHub Releases (per-tag tarball) |
| **npm** | `npm install -g sheeled` — prebuilt, no Rust toolchain, on macOS, Linux and Windows |
| **Container** | `ghcr.io/boyeesu/sheeled` (distroless, non-root) |
| **Kubernetes** | Helm chart in [`deploy/helm/sheeled`](deploy/helm/sheeled) |
| **Compose** | [`deploy/docker-compose.yml`](deploy/docker-compose.yml) |

```sh
helm install sheeled deploy/helm/sheeled --set enforcement=block --set mode=mask
```

## Roadmap

- [x] **Phase 0** — core engine, checksums, detectors, anchoring, resolver
- [x] **Phase 1** — Nigeria pack (reference)
- [x] **Phase 2** — LiteLLM + OpenAI-proxy surfaces, CLI, server
- [x] **Phase 3** — Kenya, South Africa, Ghana, Egypt packs
- [x] **Phase 4** — African-name gazetteer NER, African-language content safety
- [x] **Phase 5** — Envoy `ext_proc`, signed audit log, Helm chart
- [x] **Phase 6** — release workflows, Guardrails AI validators, Tier-2 countries

## Contributing

Contributions are welcome — **country packs are the most valuable**, and there is
a step-by-step guide in [`CONTRIBUTING.md`](CONTRIBUTING.md). Detection quality is
the product, so false-positive and false-negative reports are first-class; use
the [issue templates](.github/ISSUE_TEMPLATE). Please follow the
[Code of Conduct](CODE_OF_CONDUCT.md), and report vulnerabilities privately per
[`SECURITY.md`](SECURITY.md).

## License

Apache-2.0. See [`LICENSE`](LICENSE) and [`NOTICE`](NOTICE).
