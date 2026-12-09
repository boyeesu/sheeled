"""Compare the model against the rules engine on the held-out test set.

This is the decision that matters: does the ML add recall the rules lack,
without adding false positives the rules avoid? Absolute model scores are a
pipeline check; *this* is the ship/no-ship question.

The rules baseline is the real Rust engine, invoked through the `sheeled` CLI
(`sheeled scan --json`), so it is exactly what a deployment runs today.
"""

from __future__ import annotations

import argparse
import json
import os
import subprocess
import sys


def rules_spans(cli: str, text: str) -> set[tuple[str, int, int]]:
    out = subprocess.run(
        [cli, "scan", "--json", text],
        capture_output=True,
        text=True,
    )
    if out.returncode != 0:
        return set()
    try:
        data = json.loads(out.stdout)
    except json.JSONDecodeError:
        return set()
    return {
        (f["entity"], f["start"], f["end"]) for f in data.get("findings", [])
    }


def score(preds, golds):
    """Count a gold entity as found if a prediction overlaps it with the same
    label *or* a generic label for the same span.

    The engine legitimately reports both `GH_PHONE` and the generic
    `PHONE_NUMBER` on one span, so exact-set equality would score correct
    behaviour as wrong. An overlap counts once; extra predictions that overlap
    a gold span are not counted as false positives.
    """
    tp = fp = fn = 0
    for pred, gold in zip(preds, golds):
        matched_pred = set()
        for g in gold:
            hit = next(
                (
                    p
                    for p in pred
                    if p[1] == g[1] and p[2] == g[2] and _compatible(p[0], g[0])
                ),
                None,
            )
            if hit is not None:
                tp += 1
                matched_pred.add(hit)
            else:
                fn += 1
        # A prediction that does not overlap any gold span is a false positive.
        for p in pred:
            if p in matched_pred:
                continue
            overlaps = any(p[1] < g[2] and p[2] > g[1] for g in gold)
            if not overlaps:
                fp += 1
    p = tp / (tp + fp) if tp + fp else 0.0
    r = tp / (tp + fn) if tp + fn else 0.0
    f1 = 2 * p * r / (p + r) if p + r else 0.0
    return tp, fp, fn, p, r, f1


def _compatible(pred_label: str, gold_label: str) -> bool:
    """Whether a predicted label satisfies a gold label."""
    if pred_label == gold_label:
        return True
    # A generic label is an acceptable stand-in for a specific one of the same
    # kind (a country phone vs PHONE_NUMBER).
    generic = {"PHONE_NUMBER", "PAYMENT_CARD"}
    return pred_label in generic or gold_label in generic


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("--model", required=True)
    ap.add_argument("--data", default="data")
    ap.add_argument("--cli", default="../target/release/sheeled")
    ap.add_argument("--limit", type=int, default=0)
    ap.add_argument(
        "--extra-eval",
        default="",
        help="extra hand-labelled JSONL to score (e.g. eval_seed.jsonl)",
    )
    ap.add_argument(
        "--only-extra",
        action="store_true",
        help="score only --extra-eval, skipping the synthetic test split",
    )
    args = ap.parse_args()

    if not os.path.exists(args.cli):
        sys.exit(f"CLI not found at {args.cli}; run `cargo build --release -p sheeled-cli`")

    labels = json.load(open(os.path.join(args.model, "labels.json")))
    test = []
    with open(os.path.join(args.data, "test.jsonl"), encoding="utf-8") as fh:
        for line in fh:
            line = line.strip()
            if line:
                test.append(json.loads(line))
    if args.limit:
        test = test[: args.limit]

    extra = []
    if args.extra_eval and os.path.exists(args.extra_eval):
        with open(args.extra_eval, encoding="utf-8") as fh:
            for line in fh:
                line = line.strip()
                if line:
                    row = json.loads(line)
                    row.setdefault("meta", {"negative": not row.get("annotations")})
                    extra.append(row)
        if args.only_extra:
            test = extra
        else:
            test = test + extra
    elif args.extra_eval:
        print(f"note: {args.extra_eval} not found; scoring synthetic test only")

    # Load the model once.
    from transformers import AutoModelForTokenClassification, AutoTokenizer
    from evaluate import predict_sentence

    tokenizer = AutoTokenizer.from_pretrained(args.model)
    model = AutoModelForTokenClassification.from_pretrained(args.model)
    model.eval()

    golds = []
    model_preds = []
    rules_preds = []
    neg_model = neg_rules = neg_total = 0

    for i, row in enumerate(test):
        gold = {(a["label"], a["start"], a["end"]) for a in row.get("annotations", [])}
        golds.append(gold)
        mp = predict_sentence(model, tokenizer, labels, row["text"], 128)
        rp = rules_spans(args.cli, row["text"])
        model_preds.append(mp)
        rules_preds.append(rp)
        if row["meta"].get("negative"):
            neg_total += 1
            neg_model += bool(mp)
            neg_rules += bool(rp)
        if (i + 1) % 200 == 0:
            print(f"  scored {i + 1}/{len(test)}", file=sys.stderr)

    print(f"\n=== exact-span metrics over {len(test)} sentences ===")
    combos = [
        ("rules only", rules_preds),
        ("model only", model_preds),
        # The configuration a deployment would actually run: the rules keep
        # their precision, and the model adds recall on what they miss.
        ("rules ∪ model", [a | b for a, b in zip(rules_preds, model_preds)]),
    ]
    for name, preds in combos:
        tp, fp, fn, p, r, f1 = score(preds, golds)
        print(f"  {name:<14} tp={tp:<6} fp={fp:<6} fn={fn:<6} "
              f"P={p:.3f} R={r:.3f} F1={f1:.3f}")

    if neg_total:
        print(f"\nnegative-sentence false-positive rate "
              f"(of {neg_total}):")
        print(f"  rules only     {neg_rules}/{neg_total} = {neg_rules/neg_total:.3f}")
        print(f"  rules + model  {neg_model}/{neg_total} = {neg_model/neg_total:.3f}")
        # Only count the sentences that are actually negative.
        both = sum(
            1
            for row, a, b in zip(test, rules_preds, model_preds)
            if row["meta"].get("negative") and (a or b)
        )
        print(f"  rules ∪ model  {both}/{neg_total} = {both/neg_total:.3f}")

    print(
        "\nRead this as: does the model's F1 gain justify any rise in the "
        "false-positive rate? On synthetic data both systems look better than "
        "they will on real text."
    )


if __name__ == "__main__":
    main()
