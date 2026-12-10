# Contributing to Sheeled

Thanks for helping build a guardrail for AI in Africa. This guide covers how to
set up, what we expect from a change, and how to add a country pack — the most
common and most valuable contribution.

By participating you agree to the [Code of Conduct](CODE_OF_CONDUCT.md).

## Quick start

```sh
git clone https://github.com/boyeesu/sheeled
cd sheeled
cargo build                       # build the workspace
cargo test --workspace            # run all tests
./demo.sh                         # a guided tour of every surface
```

The workspace needs **Rust 1.92+**. The floor is set by the ONNX backend: its
`ort` dependency (2.0.0-rc.15, whose `tls-rustls` feature we use) requires 1.92.
The workspace declares this as `rust-version` in the root `Cargo.toml`, so
Cargo's MSRV-aware resolver will not pull in a dependency the toolchain cannot
build. Without the ONNX feature the rest of the workspace builds on older
compilers. Python 3.11+ is only needed for the Guardrails AI integration.

## Before you open a PR

Run the same gate CI runs — all four must pass:

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo test -p sheeled-ner --features onnx    # the opt-in ONNX feature
```

`-D warnings` is enforced: clippy warnings fail the build, so fix them rather
than allowing them. If you touch the Helm chart, also run `helm lint
deploy/helm/sheeled`.

## What we look for in a change

- **One idea per PR.** A bug fix does not need a refactor attached.
- **Tests with the code.** New detection logic without a test is not reviewable;
  a false positive you fixed without a regression test will come back.
- **Comments that explain *why*.** The *what* is the code. The legal reasoning
  behind a rule, the source you took an identifier format from, and the
  trade-off you rejected belong in a comment or a doc.
- **No new heavyweight dependencies** without saying so in the PR description.
  The engine is deliberately small and audit-friendly.
- **Nothing that only works against a live cloud service.** Sheeled is
  on-prem-first; core paths must run offline.

## Adding a country pack

Country packs live in `crates/sheeled-packs/src/<cc>/` and are the heart of the
project. A pack is small and mostly declarative:

1. **Create the module.** `crates/sheeled-packs/src/<cc>/mod.rs` implements the
   `CountryPack` trait (see `ng/` as the reference). Register it in
   `crates/sheeled-packs/src/lib.rs`.
2. **Identifiers.** Add detectors in `detectors.rs` — a regex for the shape, a
   checksum where one exists (`crates/sheeled-checksum`), and an anchor keyword
   so the value is only reported with context. Mark anything you cannot confirm
   as low-confidence rather than dropping it silently.
3. **Transfer regime.** Encode the cross-border rule as Rego in
   `crates/sheeled-policy` (`policies/`). Cite the statute. If you model an
   adequacy assumption (as we do for Malabo), say so explicitly in a comment —
   label a judgement call as a judgement call.
4. **Breach duty.** Fill in `BreachNotification` with the law's own standard and
   the statutory clock. `None` means the jurisdiction has no general duty — a
   real and reportable answer.
5. **Tests.** Every identifier needs a positive and a negative fixture, and the
   checksum needs a known-bad value. Run `cargo test -p sheeled-packs`.
6. **Docs.** Add a row to the coverage table in `README.md` and any nuance to
   `docs/policy.md` and `docs/compliance/disclaimer.md`.

**Cite your sources.** Every format and every legal rule should trace to a named
source (a statute, a regulator circular, an ISO/SWIFT spec). If you inferred
something, write "inferred from …" — do not present a guess as a citation.

## Reporting a false positive or false negative

Detection quality is the product. When you report:

- include the **exact input text** (redact anything sensitive first),
- say what you **expected** and what you **got** (entity, span, confidence),
- note the **jurisdiction** and the command or endpoint you used.

A minimised reproduction is worth more than a screenshot.

## Commit messages

Conventional-ish, imperative, and specific — explain the change and the reason:

```
ng: reject NUBAN candidates whose bank code is not in CBN_BANK_CODES

The mod-10 check alone accepts ~1 in 10 arbitrary 10-digit strings.
Anchoring to a known bank code is what makes an unanchored account
number worth reporting. Codes current as of the 2024 CBN circular.
```

## Licensing of contributions

Sheeled is Apache-2.0. By submitting a contribution you agree it is licensed
under the same terms (inbound = outbound, per section 5 of the Apache License).
Do not paste code from a **non-commercial** or incompatibly-licensed source —
this includes several African NLP corpora. If you are unsure whether a dataset is
commercially usable, ask before opening the PR.
