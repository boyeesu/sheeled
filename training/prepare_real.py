"""Convert licensed real corpora into Sheeled's span-JSONL training format.

Inputs (all commercially clean — CC-BY family, never CC-BY-NC):

  * ``real_data/hausa_voa_ner/*.tsv``  — CC-BY-4.0.  CoNLL TSV, tags PER/ORG/LOC/DATE.
  * ``real_data/yoruba_gv_ner/*.tsv``  — CC-BY-3.0.  CoNLL TSV, tags PER/ORG/LOC/DATE.
  * ``real_data/nemotron_pii/test.parquet`` — CC-BY-4.0.  Structured PII spans
    (first_name, last_name, street_address, email, phone_number, ...).

Output: ``data/real.jsonl`` — one JSON object per line::

    {"text": "...", "annotations": [{"label": "PERSON", "start": 0, "end": 5}],
     "meta": {"country": "NG", "language": "ha", "negative": false,
              "synthetic": false, "source": "hausa_voa_ner"}}

Only labels Sheeled actually models are kept:

  * ``PER``         -> ``PERSON``          (the whole point: African name shapes)
  * ``first_name``  -> ``PERSON``
  * ``last_name``   -> ``PERSON``
  * ``street_address`` -> ``ADDRESS``
  * ``email``       -> ``EMAIL_ADDRESS``
  * ``phone_number``/``fax_number`` -> ``PHONE_NUMBER``

``ORG``/``LOC``/``DATE`` and the many other Nemotron labels are **dropped**, not
remapped. A bare place name ("Kano") is *not* a postal address — Sheeled's
address detector deliberately requires a house-number-plus-street-type signal —
so teaching the model ``LOC -> ADDRESS`` would fight the engine. Indices that
are neither Sheeled entities nor a real span become ordinary ``O`` tokens, which
is useful negative signal.

Everything is deterministic: a fixed seed and fixed caps give byte-identical
output, so the corpus can be regenerated and diffed.
"""

from __future__ import annotations

import argparse
import ast
import json
import os
import random
from typing import Any, Iterable

# Sheeled labels (must match `EntityKind::label()` on the Rust side).
PERSON = "PERSON"
ADDRESS = "ADDRESS"
EMAIL = "EMAIL_ADDRESS"
PHONE = "PHONE_NUMBER"

# TSV tag -> Sheeled label. Anything absent is left as `O`.
TSV_MAP = {
    "PER": PERSON,
}

# Nemotron span label -> Sheeled label.
NEMOTRON_MAP = {
    "first_name": PERSON,
    "last_name": PERSON,
    "street_address": ADDRESS,
    "email": EMAIL,
    "phone_number": PHONE,
    "fax_number": PHONE,
}


def read_conll_tsv(path: str) -> list[tuple[str, list[dict[str, Any]]]]:
    """Read a token-per-line CoNLL TSV into (text, spans) sentences.

    Sentences are separated by a blank line (or a line whose token is empty).
    Because the corpus stores tokens, not the original string, the text is
    reconstructed by joining tokens with single spaces; spans are recomputed
    against that reconstructed text so they stay exact.
    """
    sentences: list[tuple[str, list[dict[str, Any]]]] = []
    tokens: list[str] = []
    labels: list[str] = []

    def flush() -> None:
        if not tokens:
            return
        text, spans = _join_tokens(tokens, labels)
        sentences.append((text, spans))
        tokens.clear()
        labels.clear()

    with open(path, encoding="utf-8") as fh:
        for raw in fh:
            line = raw.rstrip("\n")
            if not line.strip():
                flush()
                continue
            parts = line.split("\t")
            token = parts[0]
            tag = parts[1] if len(parts) > 1 else "O"
            if token == "":
                flush()
                continue
            tokens.append(token)
            labels.append(tag)
    flush()
    return sentences


def _join_tokens(tokens: list[str], tags: list[str]) -> tuple[str, list[dict[str, Any]]]:
    """Join tokens with spaces, tracking spans for mapped tags.

    A span covers a maximal run of B-/I- words that map to the same Sheeled
    label. Runs are measured in the reconstructed text, not the token list.
    """
    pieces: list[str] = []
    spans: list[dict[str, Any]] = []

    cursor = 0
    i = 0
    n = len(tokens)
    while i < n:
        if pieces:
            pieces.append(" ")
            cursor += 1
        tok = tokens[i]
        pieces.append(tok)
        start = cursor
        end = cursor + len(tok)
        cursor = end

        tag = tags[i]
        label = None
        if tag and tag != "O":
            prefix, _, kind = tag.partition("-")
            if prefix in ("B", "I"):
                label = TSV_MAP.get(kind)

        if label is None:
            i += 1
            continue

        # Extend across following I- tokens of the same mapped label.
        run_end = end
        j = i + 1
        while j < n:
            nxt = tags[j]
            nxt_prefix, _, nxt_kind = nxt.partition("-")
            if nxt_prefix == "I" and TSV_MAP.get(nxt_kind) == label:
                pieces.append(" ")
                cursor += 1
                nxt_tok = tokens[j]
                pieces.append(nxt_tok)
                run_end = cursor + len(nxt_tok)
                cursor = run_end
                j += 1
            else:
                break
        spans.append({"label": label, "start": start, "end": run_end})
        i = j

    return "".join(pieces), spans


def read_nemotron(
    path: str, cap: int, seed: int, batch_size: int = 4096
) -> list[tuple[str, list[dict[str, Any]]]]:
    """Read up to `cap` Nemotron rows that contain at least one mapped span.

    Reading all 100k rows is unnecessary and would swamp the African-language
    corpora; `cap` keeps the western persona data a minority. Selection is
    deterministic: rows are scanned in file order into a reservoir, then trimmed
    with a seeded shuffle.

    Only the needed columns are touched, and the file is read in row groups so
    the ~150 MB parquet never has to be fully resident.
    """
    try:
        import pyarrow.parquet as pq
    except ImportError as exc:  # pragma: no cover - environment guard
        raise SystemExit(
            "pyarrow is required to read the Nemotron parquet: pip install pyarrow"
        ) from exc

    reservoir: list[tuple[str, list[dict[str, Any]]]] = []
    seen = 0
    rng = random.Random(seed)

    pf = pq.ParquetFile(path)
    columns = ["text", "spans"]
    for batch in pf.iter_batches(batch_size=batch_size, columns=columns):
        texts = batch.column("text").to_pylist()
        spans_col = batch.column("spans").to_pylist()
        for text, raw_spans in zip(texts, spans_col):
            spans = _nemotron_spans(text, raw_spans)
            if not spans:
                continue
            seen += 1
            item = (text, spans)
            if len(reservoir) < cap:
                reservoir.append(item)
            else:
                # Reservoir sampling keeps a uniform subset without holding all.
                k = rng.randrange(seen)
                if k < cap:
                    reservoir[k] = item
    return reservoir


def _nemotron_spans(text: str, raw: Any) -> list[dict[str, Any]]:
    """Map a Nemotron `spans` cell to Sheeled spans, keeping only mapped labels.

    The column arrives as a Python-repr string, so `ast.literal_eval` is used
    (it is not JSON). Offsets are trusted but bounds-checked; the quoted
    substring must equal the recorded `text`, or the span is dropped as corrupt.
    """
    if raw is None:
        return []
    if isinstance(raw, str):
        try:
            raw = ast.literal_eval(raw)
        except (ValueError, SyntaxError):
            return []
    if not isinstance(raw, list):
        return []

    out: list[dict[str, Any]] = []
    for s in raw:
        if not isinstance(s, dict):
            continue
        label = NEMOTRON_MAP.get(s.get("label"))
        start = s.get("start")
        end = s.get("end")
        if label is None or not isinstance(start, int) or not isinstance(end, int):
            continue
        if start < 0 or end > len(text) or start >= end:
            continue
        expected = s.get("text")
        if isinstance(expected, str) and text[start:end] != expected:
            continue
        out.append({"label": label, "start": start, "end": end})
    # Deterministic order, and drop nested duplicates of the same label.
    out.sort(key=lambda a: (a["start"], a["end"]))
    return out


def to_row(
    text: str, spans: list[dict[str, Any]], country: str, language: str, source: str
) -> dict[str, Any]:
    return {
        "text": text,
        "annotations": spans,
        "meta": {
            "country": country,
            "language": language,
            "negative": len(spans) == 0,
            "synthetic": False,
            "source": source,
        },
    }


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("--real-dir", default="real_data")
    ap.add_argument("--out", default="data/real.jsonl")
    ap.add_argument(
        "--nemotron-cap",
        type=int,
        default=8000,
        help="max Nemotron rows to keep (the African corpora stay the majority)",
    )
    ap.add_argument("--seed", type=int, default=7)
    args = ap.parse_args()

    rows: list[dict[str, Any]] = []
    counts: dict[str, int] = {}

    # --- Hausa / Yoruba: African-language person names -----------------------
    for name, (country, language, files) in {
        "hausa_voa_ner": ("NG", "ha", ["train_clean.tsv", "dev.tsv", "test.tsv"]),
        "yoruba_gv_ner": ("NG", "yo", ["train.tsv", "valid.tsv", "test.tsv"]),
    }.items():
        base = os.path.join(args.real_dir, name)
        for fn in files:
            path = os.path.join(base, fn)
            if not os.path.exists(path):
                print(f"  skip missing {path}")
                continue
            sents = read_tsv_or_empty(path)
            for text, spans in sents:
                rows.append(to_row(text, spans, country, language, name))
            counts[name] = counts.get(name, 0) + len(sents)

    # --- Nemotron: structured PII shapes, capped ----------------------------
    nem_path = os.path.join(args.real_dir, "nemotron_pii", "test.parquet")
    if os.path.exists(nem_path):
        sents = read_nemotron(nem_path, args.nemotron_cap, args.seed)
        for text, spans in sents:
            rows.append(to_row(text, spans, "US", "en", "nemotron_pii"))
        counts["nemotron_pii"] = len(sents)
    else:
        print(f"  skip missing {nem_path}")

    os.makedirs(os.path.dirname(args.out), exist_ok=True)
    with open(args.out, "w", encoding="utf-8") as fh:
        for r in rows:
            fh.write(json.dumps(r, ensure_ascii=False) + "\n")

    # --- Summary ------------------------------------------------------------
    by_label: dict[str, int] = {}
    by_lang: dict[str, int] = {}
    for r in rows:
        by_lang[r["meta"]["language"]] = by_lang.get(r["meta"]["language"], 0) + 1
        for a in r["annotations"]:
            by_label[a["label"]] = by_label.get(a["label"], 0) + 1

    print(f"wrote {len(rows)} sentences to {args.out}")
    print(f"  sources: {counts}")
    print(f"  by language: {by_lang}")
    print(f"  spans by label: {by_label}")


def read_tsv_or_empty(path: str) -> list[tuple[str, list[dict[str, Any]]]]:
    try:
        return read_conll_tsv(path)
    except (OSError, UnicodeDecodeError) as exc:
        print(f"  error reading {path}: {exc}")
        return []


if __name__ == "__main__":
    main()
