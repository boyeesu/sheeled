# NER and content safety

## Why this is the hardest part

African-language NER is under-served. A model trained mostly on western text
will tag "John Smith" and miss "Chidinma Nwachukwu", or mislabel "Ibadan" as an
organisation. Content moderation has the same problem in reverse: English
toxicity models misfire on Pidgin intensifiers and miss code-switched slurs.

Sheeled therefore does not pretend to solve this with one model. It layers
evidence, strongest and most portable first.

## Named-entity recognition

The `sheeled-ner` crate defines one trait:

```rust
pub trait NerBackend: Send + Sync {
    fn name(&self) -> &'static str;
    fn tag(&self, input: &str) -> Vec<NerTag>;
    /// True for curated dictionaries, false for statistical models. Decides
    /// how the engine reads a tag (see below).
    fn is_dictionary(&self) -> bool { false }
}
```

Three implementations ship:

| Backend | Status | Notes |
|---|---|---|
| `NullNer` | ships | Finds nothing. The default for rules-only builds. |
| `GazetteerNer` | ships | Dictionary of African given names, surnames, places and languages. Offline, auditable, no model weights. `is_dictionary() == true`. |
| `OnnxNer` | feature `onnx` | ONNX token-classification backend (BIO tagging, HF `tokenizer.json`). Compiles and is unit-tested; the weights it loads come from `training/` or the deployment (see below). Off by default (large native dependency). |

### How a tag becomes a finding

A backend never decides an outcome. Its tags attach to a candidate only when the
tag **supports that candidate's entity**, and the two kinds of backend are read
differently:

- A statistical **model** predicts a concrete entity (`NG_NIN`, `PERSON`, …).
  Its tag supports exactly that entity, and it is recorded as **`NerScore`**
  evidence, which the resolver gates behind `ner_threshold` (default 0.85).
- A curated **dictionary** tags a *word* (a name part, a place), not an entity.
  Its tag is recorded as **`DictionaryHit`** evidence, which carries the source
  and matched term and is **not** threshold-gated — a dictionary is either
  certain a term is on its list or it is not.

Matching on span alone was a bug: NIN and BVN share the 11-digit shape and one
tag would fire both. Support is therefore entity-specific.

Only `PERSON` and `ADDRESS` are *unstructured* — the entities no pattern can
enumerate. Their candidates come from the person/address detectors, and they
fire **only** with support: a `PERSON` candidate needs a gazetteer hit or a model
score, so a build with no model and no matching dictionary entry stays silent on
names rather than guessing. An `ADDRESS` candidate fires on its structural
signal (a house number next to a street type) or on support. Every other entity
is structured: a checksum, a format, or an anchor keyword decides it.

### The ONNX backend

`OnnxNer` runs a Hugging Face-style token-classification model through ONNX
Runtime (for example a fine-tuned XLM-RoBERTa, whose tokenizer covers Swahili,
Hausa, Yoruba, Amharic and Arabic alongside English). It is complete and
compiles behind the `--features onnx` flag, and its token-merge, softmax and
windowing helpers are unit-tested. A deployment supplies:

- an ONNX model (inputs `input_ids`, `attention_mask`; output `logits`
  `[batch, seq, num_labels]`),
- a HF `tokenizer.json`,
- a label list (from the model's `config.json` `id2label`, typically), and
- a label→entity map for any labels that are not Sheeled's own (see
  `resolve_label`).

Inputs longer than the model's context are processed in **overlapping windows**
rather than truncated, so an entity near the end of a long document is still
found; the overlap is merged so a name split across a window boundary comes back
whole. The default window is 512 tokens (XLM-R's limit); `with_max_length`
lowers it for a smaller model.

The build uses `ort`'s `download-binaries` feature, which fetches a prebuilt ONNX
Runtime; a deployment that ships its own runtime should switch the dependency to
`load-dynamic`.

### The gazetteer is deliberately conservative

A gazetteer hit is **supporting evidence, not proof** — many African names are
also ordinary words in other contexts — so it is recorded as a `DictionaryHit`
and cannot by itself turn a bare digit string into a finding. It *can* supply the
support a `PERSON` or `ADDRESS` candidate needs, and unlike a model score it is
not subject to `ner_threshold`.

Contributors extend it per country and per language in
`crates/sheeled-ner/src/gazetteer.rs`, or at runtime with
`GazetteerNer::extend_given_names`.

## Content safety

Content safety is a **curated, per-language lexicon**, not a model. A lexicon is
plain JSON in `crates/sheeled-ner/lexicons/<lang>.json`:

```json
{
  "language": "pcm",
  "name": "Nigerian Pidgin",
  "terms": [
    { "term": "send your pin", "category": "fraud",
      "severity": "high", "action": "block" }
  ]
}
```

### Categories and actions

Six categories: `hate_speech`, `harassment`, `self_harm`, `sexual`, `violence`
and `fraud`. Three actions: `flag`, `redact`, `block`. **Ambiguous hits default
to `flag`, never `block`** — a false block is worse than a missed signal.

### What ships

The built-in lexicons (`pcm`, `sw`, `ha`) focus on **fraud and scam patterns**,
which are a genuine and well-documented problem in African mobile money and are
safe to publish. Categories that need operator judgement (hate speech,
harassment) ship as clearly-marked **placeholders**: an operator supplies their
own terms, because publishing a slur list invites both false positives and
misuse.

### Extending it

Drop a JSON file into `lexicons/` and add it to the `BUILTIN` array, or load one
at runtime with `ContentChecker::add_lexicon`. No Rust changes are needed to
add terms.

## Honest limits

- The gazetteer is a starter set, not exhaustive. It will miss uncommon names.
- Matching is case-insensitive whole-token, with no stemming or fuzzy matching.
  This is a deliberate choice to avoid false blocks, at the cost of recall.
- The lexicon does not understand context. It cannot tell reclaimed usage from
  an insult; that is why the default action is `flag`.
- The ONNX backend builds, is unit-tested, and now ships a validated model (see
  below), but it is a **recall-boosting assist behind a confidence threshold**,
  not a standalone detector. The remaining gap is real, licensed, hand-labelled
  text — more of it, and more African languages — not code.

### Trained models: what they can and cannot do

`training/` (see `training/README.md`) fine-tunes and exports a model end to end,
and the exported ONNX loads through `OnnxNer`. The pipeline is **commercially
clean**: synthetic data generated by `sheeled dataset train`, plus **CC-BY**
real corpora (Hausa VOA NER, Yoruba GV NER, Nemotron-PII). MasakhaNER is
CC-BY-**NC** and is deliberately excluded.

**What the model can do.** NER evidence attaches to *candidates*; it never
creates one. On **structured identifiers** it lets an **anchored** entity fire
when its keyword is missing, because the bare-digit candidate already exists.
Measured through the engine on 200 unanchored identifiers
(`training/eval_hard.jsonl`), v4 at threshold 0.85:

```
rules only     P=1.000 R=0.440
rules + model  P=0.929 R=0.520   (16 spans recovered, 8 extra false positives)
```

**The bigger v4 gain is unstructured data.** `PERSON` and `ADDRESS` are now
first-class entities, so the model also finds the names and addresses no pattern
can enumerate. On a held-out slice of the test split — 800 positive and 600
negative rows, `training/eval_person_holdout.jsonl`, scored at threshold 0.85:

```
rules only     P=0.874 R=0.136
rules + model  P=0.866 R=0.816
```

Recall on names and addresses rises from **0.14 to 0.82** at essentially
unchanged precision. This is the first model version for which turning the
backend on is worth it.

**Which version.** v1–v3 were synthetic-only; **v4 is the first trained on the
licensed real corpora as well.** On the same held-out set v3, which has no
`PERSON`/`ADDRESS` labels, scores exactly the rules baseline. On the mixed
synthetic-and-real validation split v4 reaches **P=0.969 R=0.963** with a
**per-sentence negative false-positive rate of 0.28%**; on the 600 real negative
rows of the holdout it fires on **none** at threshold ≥0.85.

**A measurement trap worth recording.** Nemotron labels a multi-word name *per
token* (`"Bilal"`, `"Rahimi"`), while the engine emits it as one span
(`"Bilal Rahimi"`). Scored naively, that correct prediction is two false
positives and two false negatives at once, and it dragged apparent precision
down to 0.55. `eval_ner` now merges adjacent same-label gold spans separated by
a single space before scoring, so the number measures detection rather than
tokenisation. Anyone evaluating on a per-token corpus must do the same.

**Why it is still off by default.** It is an *assist*: it emits some non-gold
spans and is only as good as the text it saw. It stays an opt-in upgrade gated
behind `ner_threshold`. Turning it on is safe by design — it can only add
supporting evidence to a candidate a detector already produced, never invent an
entity.

**Known limit — and a lever that turned out not to be the binding one.** We
trained v5 at a 256-token ceiling (vs v4's 128) expecting a long-document gain.
It bought almost nothing: on 589 held-out rows longer than the old ceiling, v5
moved recall from 0.83 to 0.84 on names/addresses at the same precision, while
being slightly *worse* on the general split (F1 0.954 vs 0.966). So **v4 stays
the shipped model**, and the honest read is that long-document recall is a
**data** ceiling (more licensed African-language text), not one a bigger context
window fixes. The full result is under "Fifth run (v5)" in `training/README.md`.

> Training runs are versioned under `training/model*`; `training/README.md`
> records the exact command and the per-model numbers. Long inputs are windowed
> rather than truncated, so recall does not collapse on the long documents that
> a proxy sees.
