# Sheeled architecture

## The pipeline

```
                 ┌──────────────┐
   text ────────►│  detectors   │  regex / checksum / structural
                 └──────┬───────┘
                        │  Candidate { entity, span, evidence }
                        ▼
                 ┌──────────────┐
                 │   anchors    │  attach ContextKeyword evidence
                 └──────┬───────┘
                        │
                        ▼
                 ┌──────────────┐
                 │   resolver   │  evidence -> confidence; suppress noise
                 └──────┬───────┘
                        │  Finding { entity, span, confidence, uncertainty }
                        ▼
        ┌───────────────┼────────────────┐
        ▼               ▼                ▼
   ┌─────────┐    ┌───────────┐    ┌──────────┐
   │ block / │    │  redact   │    │  audit   │
   │ observe │    │           │    │          │
   └─────────┘    └───────────┘    └──────────┘
```

The central design decision is that **a detector never returns a trusted
finding**. It returns *candidates carrying evidence*, and one resolver decides
what is real. This is what keeps checksum evidence, structural evidence and
context evidence comparable in a single place.

Findings then drive one of three actions, chosen by `--enforcement`: **block**
(reject the payload), **redact** (rewrite it), or **observe** (report and pass
through). Every action is decided from what was *found* — there is no origin or
destination input, and no policy stage between the resolver and the actor.

## Why evidence, not verdicts

Only a handful of the identifiers Sheeled targets carry a checksum strong enough
to stand alone, and one that looks strong is not:

| Checksum can stand alone | Checksum is weak or absent |
|---|---|
| South African ID number (Luhn + embedded date) | Nigerian NIN, BVN |
| Payment cards (Luhn **and** a BIN prefix) | **CBN NUBAN** (bank code unknown → ~60% false-pass; anchored) |
| | Nigerian TIN (all three formats), Ghana Card PIN, Egyptian national ID |
| | Kenyan national ID, KRA PIN |

Everything in the right-hand column is a bare digit string that collides with
amounts, dates, phone numbers and serials. So those entities **require a context
anchor** and are suppressed without one. That rule lives in one place — the
scoring policy — rather than being spread across detectors.

## Crates

| Crate | Responsibility |
|---|---|
| `sheeled-core` | Vocabulary: `EntityKind`, `Span`, `Candidate`, `Evidence`, `Finding`, the `Detector` and `CountryPack` traits, the `Resolver` |
| `sheeled-checksum` | Luhn, CBN NUBAN mod-10, weighted mod-11 |
| `sheeled-detect` | Regex, checksum and structural detectors |
| `sheeled-anchor` | Context-keyword anchoring |
| `sheeled-engine` | Wires detectors → anchors → resolver; de-duplicates |
| `sheeled-redact` | Masking and reversible pseudonymisation |
| `sheeled-packs` | Country packs |

## Country packs

A pack implements `CountryPack`:

```rust
fn code(&self) -> Jurisdiction;
fn detectors(&self) -> Vec<Box<dyn Detector>>;
fn scoring(&self) -> ScoringPolicy;
fn anchors(&self) -> Vec<(EntityKind, Vec<&'static str>)>;
fn uncertainties(&self) -> Vec<Uncertainty>;
```

Five methods, all about recognising a country's identifiers. A pack declares no
legal behaviour, so it cannot disagree with the engine about what a finding
means — it only decides what counts as a finding.

Adding a country means adding a module under `sheeled-packs/src/<code>/` and
registering it in `sheeled-packs/src/lib.rs`. No core changes.

## Uncertainty

`uncertainties()` returns every format the pack ships that is *not*
authoritatively confirmed. These are attached to findings rather than silently
dropped, so operators can see which detections to treat with caution. The
design principle is **fail open with logging**, never fail silent.
