# Synthetic data generation

There is no downloadable corpus tagged for African PII. Nothing on HuggingFace
says "this 11-digit number is a Nigerian NIN". So Sheeled builds its own, from
the formats and checksums it already implements.

The `sheeled-dataset` crate generates data for two purposes from one source:

1. **Training data** — BIO-tagged sentences, in the exact scheme the ONNX NER
   backend consumes.
2. **A regression corpus** — labelled sentences to run the rules engine over,
   as a fuzzer that also checks for over-firing.

## Why generate at all

Two of the three label sets a model needs cannot be downloaded, so they have to
be made:

| Label set | Source | Owned by you? |
|---|---|---|
| ID numbers + context | Synthetic, checksum-driven | Yes |
| Fraud/scam phrasing | Seeded, grown | Mostly |
| Names/addresses | Synthetic (curated African lists) **and** licensed CC-BY corpora (Hausa VOA, Yoruba GV, Nemotron-PII) | Yes / borrowed (CC-BY) |
| Evaluation set | Hand-labelled + held-out real | Yes — required |

This crate covers the first two rows and the synthetic share of the third. The
`verify` command covers the engine regression half of the last row. The real
corpora are converted by `training/prepare_real.py`; note that MasakhaNER is
**CC-BY-NC** and is deliberately *not* used.

## The key design choice: reuse, don't re-implement

The generator calls the *same* functions the engine uses:

- a generated NUBAN is validated by `sheeled_checksum::nuban_check_digit`;
- the bank codes come from `sheeled_packs::ng::detectors::CBN_BANK_CODES`;
- anchor keywords come from each pack's `CountryPack::anchors`;
- expected outcomes come from each pack's `CountryPack::scoring`.

This means the generator and the detectors **cannot drift apart**. Early
versions of this crate had its own copies of those lists, and the regression
corpus immediately caught the divergence (see "What this caught" below).

## Usage

```sh
# BIO-tagged training data (JSON Lines)
sheeled dataset train --count 20000 --seed 1 --out train.jsonl

# Regression corpus with expected entities (JSON)
sheeled dataset regression --count 5000 --seed 1 --out corpus.json

# Build a corpus and run the engine over it
sheeled dataset verify --count 10000 --seed 1
```

Output is **deterministic**: the same `--count` and `--seed` produce
byte-identical output, so a dataset can be regenerated, diffed and cited.

### Training format

```json
{"text":"Details — BVN: 26951426456 — received.","tokens":["Details","—","BVN:","26951426456","—","received."],"tags":["O","O","O","B-NG_BVN","O","O"]}
```

Labels are the entity's machine label (`NG_BVN`), so a fine-tuned model's
`id2label` lines up with what the engine already uses.

Roughly one sentence in five is a **negative** — a bare value with no anchoring
context, tagged all-`O` — so the model learns that a digit run alone is not an
entity. Negatives use `non_colliding_digits`, which keeps redrawing until it
finds a run no checksum accepts, because a "negative" the engine legitimately
flags is a broken test, not a finding.

## What this caught

The corpus is not just training data; running it against the engine found real
bugs, which is the point:

- **Hyphenated anchors never matched real text.** `national-id` (one token)
  could not match "national ID" (two tokens). Fixed in `sheeled-anchor`, which
  now treats hyphens as token separators on both sides.
- **No detector emitted a JTB TIN candidate.** `NG_TIN_JTB` was declared in the
  pack's scoring and anchors but never fired. Added the missing detector.
- **Email addresses and E.164 phone numbers were never detected at all.** They
  existed as `EntityKind` variants with no detector in any pack. Added a
  cross-cutting `universal` detector that runs for every pack.

## Honest limits

- **Synthetic data teaches the generator's distribution, not the world's.** A
  model trained only on this looks excellent on its own test split and mediocre
  in production. Mix in real text (the licensed CC-BY corpora, your own traffic)
  and hold out a hand-labelled test set — never evaluate on synthetic data.
- **Names and addresses are synthesised from curated lists, and that is only a
  start.** The generator draws on the same African name and street lists the
  gazetteer uses, so the two cannot drift, but a list is not a language. Real
  coverage of the name axis comes from the licensed corpora and your own data.
- **Ambiguity is modelled, not solved.** A bare 10-digit number is honestly a
  NUBAN, a JTB TIN and a South African tax reference at once. Scanning all packs
  at once will pick one; use per-jurisdiction scanning to disambiguate. The
  corpus marks these cases `ambiguous` rather than pretending there is one
  right answer.

## Training a model on this data

`training/` turns the span output into a fine-tuned token classifier and
exports it to ONNX for the `sheeled-ner` backend. It is commercial-clean: the
synthetic data is generated here, and the real data added on top is **CC-BY**
(Hausa VOA NER, Yoruba GV NER, Nemotron-PII) — never a CC-BY-**NC** corpus such
as MasakhaNER. See `training/README.md`.

Three things the generator guarantees for training, learned the hard way:

- **Multi-entity sentences.** A quarter of positive sentences carry two
  entities, because a model trained on one-entity sentences mislabels the
  second identifier in a prompt.
- **Keyword-free carriers for names and addresses.** Unstructured personal data
  is not placed after the word *name*; it appears in ordinary prose, so the
  model does not learn "a name only follows the word name".
- **No untrainable labels.** An entity with no value pattern (AfriGo has no
  published BIN) is excluded, because a model cannot separate identical text
  and would only learn to guess. `entities::untrainable` records the reason.
