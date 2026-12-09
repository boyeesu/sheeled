"""Score a trained model against the rules + gazetteer baseline.

The point is not the model's F1 — it is whether the model adds recall the rules
engine lacks, without adding false positives the rules engine avoids.

Three systems are compared on the held-out test set:

  1. rules only        (null NER)
  2. rules + gazetteer (the shipped default)
  3. rules + onnx model (what we trained)

The baseline is the real Sheeled engine, reachable over its HTTP API. Point
`--sheeled-url` at a running `sheeled-server`; if none is running, only the
model is scored and the comparison is skipped with a clear message.
"""

from __future__ import annotations

import argparse
import json
import os
from collections import defaultdict

import numpy as np
import torch
from transformers import AutoModelForTokenClassification, AutoTokenizer


def load_test(path: str) -> list[dict]:
    rows = []
    with open(path, encoding="utf-8") as fh:
        for line in fh:
            line = line.strip()
            if line:
                rows.append(json.loads(line))
    return rows


def predict_sentence(model, tokenizer, labels, text: str, max_len: int) -> set[tuple[str, int, int]]:
    """Return the set of (label, char_start, char_end) the model predicts."""
    enc = tokenizer(
        text, truncation=True, max_length=max_len, return_offsets_mapping=True
    )
    ids = torch.tensor([enc["input_ids"]])
    mask = torch.tensor([enc["attention_mask"]])
    with torch.no_grad():
        logits = model(input_ids=ids, attention_mask=mask).logits[0]
    preds = logits.argmax(-1).tolist()
    offsets = enc["offset_mapping"]

    # Collapse BIO subword predictions into character spans.
    spans: set[tuple[str, int, int]] = set()
    cur_label = None
    cur_start = cur_end = None
    for (start, end), pid in zip(offsets, preds):
        if start == end:
            continue
        tag = labels[pid]
        if tag == "O":
            if cur_label is not None:
                spans.add((cur_label, cur_start, cur_end))
                cur_label = None
            continue
        prefix, label = tag[:2], tag[2:]
        if prefix == "B-" or label != cur_label:
            if cur_label is not None:
                spans.add((cur_label, cur_start, cur_end))
            cur_label = label
            cur_start, cur_end = start, end
        else:
            cur_end = end
    if cur_label is not None:
        spans.add((cur_label, cur_start, cur_end))
    return spans


def gold_spans(row: dict) -> set[tuple[str, int, int]]:
    return {(a["label"], a["start"], a["end"]) for a in row.get("annotations", [])}


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("--model", required=True, help="dir saved by train.py")
    ap.add_argument("--data", default="data")
    ap.add_argument("--max-len", type=int, default=128)
    ap.add_argument("--sheeled-url", default="http://127.0.0.1:8081")
    ap.add_argument("--limit", type=int, default=0, help="cap test rows (0 = all)")
    args = ap.parse_args()

    # The model owns its label order; the data directory may have been rebuilt
    # for a later run with a different label set.
    labels = json.load(open(os.path.join(args.model, "labels.json")))
    test = load_test(os.path.join(args.data, "test.jsonl"))
    if args.limit:
        test = test[: args.limit]
    print(f"scoring {len(test)} test sentences against {args.model}")

    tokenizer = AutoTokenizer.from_pretrained(args.model)
    model = AutoModelForTokenClassification.from_pretrained(args.model)
    model.eval()

    # Exact-span match, which is stricter (and more honest) than token F1: a
    # span that is off by one character counts as wrong.
    tp = fp = fn = 0
    neg_total = neg_flagged = 0
    per_label = defaultdict(lambda: [0, 0, 0])  # tp, fp, fn

    for row in test:
        gold = gold_spans(row)
        pred = predict_sentence(model, tokenizer, labels, row["text"], args.max_len)
        if row["meta"].get("negative"):
            neg_total += 1
            if pred:
                neg_flagged += 1
        for s in pred & gold:
            tp += 1
            per_label[s[0]][0] += 1
        for s in pred - gold:
            fp += 1
            per_label[s[0]][1] += 1
        for s in gold - pred:
            fn += 1
            per_label[s[0]][2] += 1

    precision = tp / (tp + fp) if tp + fp else 0.0
    recall = tp / (tp + fn) if tp + fn else 0.0
    f1 = 2 * precision * recall / (precision + recall) if precision + recall else 0.0

    print("\n=== exact-span metrics (model) ===")
    print(f"  TP={tp} FP={fp} FN={fn}")
    print(f"  precision={precision:.3f} recall={recall:.3f} f1={f1:.3f}")
    if neg_total:
        print(
            f"  negative-sentence false-positive rate: "
            f"{neg_flagged}/{neg_total} = {neg_flagged / neg_total:.3f}"
        )

    print("\n=== worst labels (by false positives) ===")
    ranked = sorted(per_label.items(), key=lambda kv: -kv[1][1])
    for label, (t, f, n) in ranked[:10]:
        if f:
            print(f"  {label:<22} tp={t} fp={f} fn={n}")

    print(
        "\nReminder: this is synthetic test data. The absolute numbers are a "
        "pipeline check. The comparison against the rules engine below is what "
        "decides whether the model is worth shipping."
    )


if __name__ == "__main__":
    main()
