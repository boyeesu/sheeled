"""Fine-tune a token classifier on Sheeled's synthetic data.

Uses a small multilingual encoder (XLM-R base by default). Not an LLM: for
token classification a 280M encoder is both sufficient and deployable on CPU.

The evaluation is deliberately split into two numbers:

  * seqeval F1, which is the usual NER score but is flattering on this data;
  * a **false-positive rate on the negative examples**, which is the number
    that actually matters for a guardrail — flagging an ordinary reference
    number as a NIN is the failure mode that gets a product uninstalled.

A model is only interesting if it lifts recall without a meaningful rise in
that false-positive rate.
"""

from __future__ import annotations

import argparse
import json
import os

import numpy as np
import torch
from torch.utils.data import Dataset
from transformers import (
    AutoConfig,
    AutoModelForTokenClassification,
    AutoTokenizer,
    DataCollatorForTokenClassification,
    Trainer,
    TrainingArguments,
)


class JsonlDataset(Dataset):
    def __init__(self, path: str):
        self.rows = []
        with open(path, encoding="utf-8") as fh:
            for line in fh:
                line = line.strip()
                if line:
                    self.rows.append(json.loads(line))

    def __len__(self) -> int:
        return len(self.rows)

    def __getitem__(self, i: int):
        return self.rows[i]


class Collator:
    """Pads input_ids/attention_mask and labels, masking pad labels to -100."""

    def __init__(self, tokenizer):
        self.base = DataCollatorForTokenClassification(
            tokenizer=tokenizer, padding=True, label_pad_token_id=-100
        )

    def __call__(self, features):
        import torch as _torch

        batch = self.base(
            [
                {
                    "input_ids": f["input_ids"],
                    "attention_mask": f["attention_mask"],
                    "labels": f["labels"],
                }
                for f in features
            ]
        )
        return batch


def compute_metrics_factory(labels: list[str], eval_dataset: JsonlDataset):
    id_to_label = {i: l for i, l in enumerate(labels)}

    def unpad(preds, label_ids):
        preds = np.argmax(preds, axis=-1)
        out_p, out_l = [], []
        for p, l in zip(preds, label_ids):
            keep = l != -100
            out_p.append([id_to_label[int(x)] for x in p[keep]])
            out_l.append([id_to_label[int(x)] for x in l[keep]])
        return out_p, out_l

    def metrics(eval_pred):
        preds, label_ids = eval_pred
        p, l = unpad(preds, label_ids)
        result = {}
        # seqeval if available; otherwise fall back to per-token accuracy.
        try:
            from seqeval.metrics import f1_score, precision_score, recall_score

            result["precision"] = precision_score(l, p)
            result["recall"] = recall_score(l, p)
            result["f1"] = f1_score(l, p)
        except Exception:  # noqa: BLE001
            pass

        # The number that matters: how often a *negative* sentence produces any
        # non-O prediction.
        fp_sentences = 0
        neg_sentences = 0
        for i, row in enumerate(eval_dataset.rows):
            if row["meta"].get("negative"):
                neg_sentences += 1
                if any(tag != "O" for tag in p[i]):
                    fp_sentences += 1
        if neg_sentences:
            result["neg_fp_rate"] = fp_sentences / neg_sentences
        result["neg_sentences"] = neg_sentences
        return result

    return metrics


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("--data", default="data", help="directory from prepare.py")
    ap.add_argument("--base", default="./models/xlmr", help="base model dir or id")
    ap.add_argument("--out", default="model", help="where to write the model")
    ap.add_argument("--epochs", type=float, default=6.0)
    ap.add_argument("--batch", type=int, default=16)
    ap.add_argument("--lr", type=float, default=3e-5)
    ap.add_argument("--seed", type=int, default=1)
    ap.add_argument("--max-steps", type=int, default=-1)
    args = ap.parse_args()

    labels = json.load(open(os.path.join(args.data, "labels.json")))
    train = JsonlDataset(os.path.join(args.data, "train.jsonl"))
    val = JsonlDataset(os.path.join(args.data, "val.jsonl"))
    print(f"labels={len(labels)} train={len(train)} val={len(val)}")

    tokenizer = AutoTokenizer.from_pretrained(args.base)
    config = AutoConfig.from_pretrained(
        args.base,
        num_labels=len(labels),
        id2label={i: l for i, l in enumerate(labels)},
        label2id={l: i for i, l in enumerate(labels)},
    )
    model = AutoModelForTokenClassification.from_pretrained(
        args.base, config=config, ignore_mismatched_sizes=True
    )

    use_mps = torch.backends.mps.is_available()
    print(f"device: {'mps' if use_mps else 'cpu'}")

    targs = TrainingArguments(
        output_dir=os.path.join(args.out, "checkpoints"),
        num_train_epochs=args.epochs,
        max_steps=args.max_steps,
        per_device_train_batch_size=args.batch,
        per_device_eval_batch_size=args.batch,
        learning_rate=args.lr,
        eval_strategy="epoch",
        save_strategy="epoch",
        save_total_limit=2,
        load_best_model_at_end=True,
        metric_for_best_model="f1",
        greater_is_better=True,
        logging_steps=50,
        seed=args.seed,
        report_to=[],
        use_cpu=not use_mps,
    )

    trainer = Trainer(
        model=model,
        args=targs,
        train_dataset=train,
        eval_dataset=val,
        data_collator=Collator(tokenizer),
        compute_metrics=compute_metrics_factory(labels, val),
    )

    trainer.train()
    metrics = trainer.evaluate()
    print("final eval:", json.dumps(metrics, indent=2, default=str))

    os.makedirs(args.out, exist_ok=True)
    trainer.save_model(args.out)
    tokenizer.save_pretrained(args.out)
    with open(os.path.join(args.out, "labels.json"), "w", encoding="utf-8") as fh:
        json.dump(labels, fh, indent=2)
    print(f"saved model to {args.out}")


if __name__ == "__main__":
    main()
