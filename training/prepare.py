"""Turn Sheeled's span JSONL into tokenizer-aligned training data.

Input (one JSON object per line, from `sheeled dataset train --format spans`):

    {"text": "...", "annotations": [{"label": "NG_NIN", "start": 13, "end": 24}],
     "meta": {"country": "NG", "language": "en", "negative": false,
              "synthetic": true}}

Output: `train.jsonl` / `val.jsonl` / `test.jsonl`, each a JSON Lines file of
tokenized examples with `input_ids`, `attention_mask` and BIO `labels` given as
label-id sequences (the model's own `num_labels` labels).

The alignment is the point. Character spans are mapped onto the tokenizer's own
offsets, so a label lands on exactly the subwords the model sees at inference.
"""

from __future__ import annotations

import argparse
import json
import os
import random
import zlib
from collections import Counter
from typing import Any

from transformers import AutoTokenizer


def load_spans(path: str) -> list[dict[str, Any]]:
    rows = []
    with open(path, encoding="utf-8") as fh:
        for line in fh:
            line = line.strip()
            if line:
                rows.append(json.loads(line))
    return rows


def build_label_list(rows: list[dict[str, Any]]) -> list[str]:
    """The BIO label set: `O`, then `B-`/`I-` for each entity, in stable order.

    Proper BIO matters. Collapsing `B-` and `I-` onto one id would stop the
    model distinguishing where an entity *begins*, which is exactly what the
    ONNX decoder needs to see. The order is recorded so the exported
    `id2label` matches at inference time.
    """
    entities = sorted({ann["label"] for r in rows for ann in r.get("annotations", [])})
    ordered = ["O"]
    for e in entities:
        ordered.append(f"B-{e}")
        ordered.append(f"I-{e}")
    return ordered


def char_span_to_bio(
    text: str,
    annotations: list[dict[str, Any]],
    offsets: list[tuple[int, int]],
    special_mask: list[int],
    label_of: dict[str, str],
):
    """Assign a BIO tag to each token given character spans.

    `offsets` are the tokenizer's (start, end) char offsets per token;
    `special_mask` is 1 for special tokens (CLS/SEP) which always get -100.
    Returns the list of label ids (or -100 for ignored tokens).
    """
    # Sort by start so B/I assignment is deterministic.
    anns = sorted(annotations, key=lambda a: (a["start"], a["end"]))

    out = []
    # Track, per token, which annotation (if any) it belongs to, so we can tell
    # a continuing token (I-) from the first (B-).
    prev_ann_idx = None

    for i, (start, end) in enumerate(offsets):
        if special_mask[i]:
            out.append(-100)
            prev_ann_idx = None
            continue
        # A zero-width offset is a special/added token.
        if start == end:
            out.append(-100)
            prev_ann_idx = None
            continue

        # Find an annotation that overlaps this token.
        matched = None
        for idx, a in enumerate(anns):
            # Token overlaps the annotation if it starts before the end and ends
            # after the start.
            if start < a["end"] and end > a["start"]:
                matched = idx
                break

        if matched is None:
            out.append(label_of["O"])
            prev_ann_idx = None
        else:
            label = anns[matched]["label"]
            prefix = "I-" if prev_ann_idx == matched else "B-"
            key = prefix + label
            out.append(label_of.get(key, label_of["O"]))
            prev_ann_idx = matched

    return out


def signature(row: dict[str, Any]) -> str:
    """A coarse 'template family' key, for leakage-resistant splitting.

    Sentences built from the same carrier template share a shape, so splitting
    by signature keeps near-duplicates on one side of the split rather than
    leaking the same shape into train and test.

    Real corpora are the exception: their sentences are independent prose, not
    instantiations of a shared template, so grouping them by language would put
    *all* Hausa rows in one split and leave the model with no Hausa training at
    all. Each real row therefore gets its own family key and is dealt out like
    the negatives — a plain random split, which is correct when there is no
    template to leak.
    """
    meta = row.get("meta", {})
    if meta.get("synthetic") is False:
        # A stable hash (not the salted builtin `hash`) keeps the split
        # deterministic across runs.
        return f"real|{zlib.crc32(row['text'].encode('utf-8')):08x}"
    labels = ",".join(sorted(a["label"] for a in row.get("annotations", [])))
    return f"{meta['language']}|{labels or 'NEG'}"


def split(rows: list[dict[str, Any]], seed: int, val_frac: float, test_frac: float):
    """Split by template family so families do not straddle the split.

    Positives are grouped by family (language + label set) and whole families
    are assigned to one side, so the model is never tested on a template shape
    it trained on. Negatives have no label set, so they are pooled and dealt out
    proportionally instead — otherwise every negative lands in one split and the
    test set cannot measure the false-positive rate at all.
    """
    positives = [r for r in rows if r.get("annotations")]
    negatives = [r for r in rows if not r.get("annotations")]

    families: dict[str, list[dict[str, Any]]] = {}
    for r in positives:
        families.setdefault(signature(r), []).append(r)

    keys = sorted(families)
    random.Random(seed).shuffle(keys)

    n = len(keys)
    n_test = max(1, int(n * test_frac))
    n_val = max(1, int(n * val_frac))
    test_keys = set(keys[:n_test])
    val_keys = set(keys[n_test : n_test + n_val])

    train = [r for k in keys if k not in test_keys and k not in val_keys for r in families[k]]
    val = [r for k in val_keys for r in families[k]]
    test = [r for k in test_keys for r in families[k]]

    # Deal negatives out proportionally, so every split has a realistic mix.
    rng = random.Random(seed ^ 0x5EED)
    rng.shuffle(negatives)
    n_neg = len(negatives)
    n_neg_test = int(n_neg * test_frac)
    n_neg_val = int(n_neg * val_frac)
    test += negatives[:n_neg_test]
    val += negatives[n_neg_test : n_neg_test + n_neg_val]
    train += negatives[n_neg_test + n_neg_val :]
    return train, val, test


def decode_example(enc, labels: list[str], tokenizer, max_show: int = 3) -> None:
    """Print token/label alignment for a few examples, as a sanity check.

    This is the check that the span alignment is *correct*: a reviewer can see
    that labels land on the value tokens and not on punctuation or keywords.
    """
    toks = tokenizer.convert_ids_to_tokens(enc["input_ids"])
    for tok, lab in list(zip(toks, enc["labels"]))[: max_show * 12]:
        name = labels[lab] if lab >= 0 else "IGN"
        if name != "O" and name != "IGN":
            print(f"    {tok!r:>24} -> {name}")


def tokenize_split(
    rows: list[dict[str, Any]],
    tokenizer,
    labels: list[str],
    max_len: int,
    out_path: str,
    show: int = 0,
) -> dict[str, int]:
    # The label list *is* the BIO set (`O`, `B-X`, `I-X`), so ids map directly.
    label_of: dict[str, int] = {lab: i for i, lab in enumerate(labels)}

    stats = Counter()
    with open(out_path, "w", encoding="utf-8") as fh:
        for r in rows:
            enc = tokenizer(
                r["text"],
                truncation=True,
                max_length=max_len,
                return_offsets_mapping=True,
            )
            offsets = enc["offset_mapping"]
            special = enc.get("special_tokens_mask", [0] * len(enc["input_ids"]))
            labels_seq = char_span_to_bio(
                r["text"], r.get("annotations", []), offsets, special, label_of
            )
            rec = {
                # Keep the raw text and gold spans so evaluation can work in
                # character space, not just token space.
                "text": r["text"],
                "annotations": r.get("annotations", []),
                "input_ids": enc["input_ids"],
                "attention_mask": enc["attention_mask"],
                "labels": labels_seq,
                "meta": r["meta"],
            }
            if show > stats["examples"]:
                print("  alignment example:")
                decode_example(rec, labels, tokenizer)
            fh.write(json.dumps(rec, ensure_ascii=False) + "\n")
            stats["examples"] += 1
            if r.get("annotations"):
                stats["positive"] += 1
            else:
                stats["negative"] += 1
            if all(l == -100 or l == label_of["O"] for l in labels_seq) and r.get(
                "annotations"
            ):
                # A positive example whose span landed on no non-special token:
                # the span was truncated away. Worth knowing about.
                stats["span_lost"] += 1
    return dict(stats)


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument(
        "--in",
        dest="inp",
        required=True,
        action="append",
        help="raw span JSONL (repeatable; files are concatenated)",
    )
    ap.add_argument("--out", dest="out", required=True, help="output directory")
    ap.add_argument(
        "--tokenizer",
        default="microsoft/mdeberta-v3-base",
        help="HF tokenizer id or path",
    )
    ap.add_argument("--max-len", type=int, default=128)
    ap.add_argument("--seed", type=int, default=1)
    ap.add_argument("--val-frac", type=float, default=0.1)
    ap.add_argument("--test-frac", type=float, default=0.1)
    ap.add_argument(
        "--show-alignment",
        type=int,
        default=0,
        help="print token/label alignment for the first N examples",
    )
    args = ap.parse_args()

    os.makedirs(args.out, exist_ok=True)
    rows = []
    for path in args.inp:
        part = load_spans(path)
        print(f"loaded {len(part)} rows from {path}")
        rows.extend(part)
    if not rows:
        raise SystemExit(f"no rows in {args.inp}")

    labels = build_label_list(rows)
    labels_path = os.path.join(args.out, "labels.json")
    with open(labels_path, "w", encoding="utf-8") as fh:
        json.dump(labels, fh, indent=2)

    tokenizer = AutoTokenizer.from_pretrained(args.tokenizer)

    train, val, test = split(rows, args.seed, args.val_frac, args.test_frac)
    print(f"labels ({len(labels)}): {labels}")
    print(f"split sizes: train={len(train)} val={len(val)} test={len(test)}")

    for name, part in [("train", train), ("val", val), ("test", test)]:
        path = os.path.join(args.out, f"{name}.jsonl")
        stats = tokenize_split(
            part,
            tokenizer,
            labels,
            args.max_len,
            path,
            show=args.show_alignment if name == "train" else 0,
        )
        print(f"{name}: {stats}")

    print(f"\nwrote labels to {labels_path}")
    print(
        "NOTE: this is synthetic-only data. A high score here is a pipeline "
        "check, not evidence the model works on real text."
    )


if __name__ == "__main__":
    main()
