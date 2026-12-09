"""Export a trained token classifier to ONNX for the `sheeled-ner` backend.

Produces a directory the Rust `OnnxNer::load` can consume:

    model.onnx          inputs: input_ids, attention_mask
                        output: logits [batch, seq, num_labels]
    tokenizer.json      Hugging Face tokenizer
    labels.json         the BIO label list, id -> label (index is the id)

The Rust backend reads `id2label` from `config.json` in a real deployment; the
`labels.json` here is the same list in the same order, so the two agree.
"""

from __future__ import annotations

import argparse
import json
import os

import torch


class Wrapper(torch.nn.Module):
    """Return just the logits, so the ONNX graph has one clean output."""

    def __init__(self, model):
        super().__init__()
        self.model = model

    def forward(self, input_ids, attention_mask):
        out = self.model(input_ids=input_ids, attention_mask=attention_mask)
        return out.logits


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("--model", required=True, help="dir saved by train.py")
    ap.add_argument("--out", required=True, help="output dir for the ONNX bundle")
    ap.add_argument("--seq-len", type=int, default=128)
    ap.add_argument("--opset", type=int, default=17)
    args = ap.parse_args()

    from transformers import AutoModelForTokenClassification, AutoTokenizer

    os.makedirs(args.out, exist_ok=True)
    tokenizer = AutoTokenizer.from_pretrained(args.model)
    model = AutoModelForTokenClassification.from_pretrained(args.model)
    model.eval()
    wrapped = Wrapper(model)

    dummy_ids = torch.ones((1, args.seq_len), dtype=torch.long)
    dummy_mask = torch.ones((1, args.seq_len), dtype=torch.long)

    onnx_path = os.path.join(args.out, "model.onnx")
    with torch.no_grad():
        torch.onnx.export(
            wrapped,
            (dummy_ids, dummy_mask),
            onnx_path,
            input_names=["input_ids", "attention_mask"],
            output_names=["logits"],
            dynamic_axes={
                "input_ids": {0: "batch", 1: "sequence"},
                "attention_mask": {0: "batch", 1: "sequence"},
                "logits": {0: "batch", 1: "sequence"},
            },
            opset_version=args.opset,
        )

    # Tokenizer and label list travel with the graph.
    tokenizer.save_pretrained(args.out)
    labels_path = os.path.join(args.model, "labels.json")
    if os.path.exists(labels_path):
        with open(labels_path, encoding="utf-8") as fh:
            labels = json.load(fh)
        with open(os.path.join(args.out, "labels.json"), "w", encoding="utf-8") as fh:
            json.dump(labels, fh, indent=2)

    size_mb = os.path.getsize(onnx_path) / 1e6
    external_path = onnx_path + ".data"
    if os.path.exists(external_path):
        size_mb += os.path.getsize(external_path) / 1e6
    print(f"wrote {onnx_path} ({size_mb:.1f} MB including external weights)")
    print(f"wrote tokenizer + labels to {args.out}")


if __name__ == "__main__":
    main()
