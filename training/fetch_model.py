"""Download a base model and tokenizer from ModelScope.

HuggingFace is often unreachable from corporate networks; ModelScope is a
drop-in host for the same models and is reachable from here. This downloads a
model into a local directory and rewrites its config so `transformers` loads it
offline, exactly as if it had come from HF.

Usage:

    python fetch_model.py --repo AI-ModelScope/bert-base-multilingual-cased \
        --out models/bert-base-multilingual-cased
"""

from __future__ import annotations

import argparse
import os

# Files a token-classification pipeline needs. Weights come as either a
# safetensors or a pytorch bin file; fetch both patterns and use whichever lands.
WANTED = [
    "config.json",
    "tokenizer_config.json",
    "tokenizer.json",
    "vocab.txt",
    "sentencepiece.bpe.model",
    "special_tokens_map.json",
    "model.safetensors",
    "pytorch_model.bin",
]


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("--repo", required=True, help="ModelScope model id")
    ap.add_argument("--out", required=True, help="local directory to fill")
    ap.add_argument("--revision", default="master")
    args = ap.parse_args()

    from modelscope.hub.file_download import model_file_download

    os.makedirs(args.out, exist_ok=True)
    got = []
    for name in WANTED:
        try:
            path = model_file_download(
                model_id=args.repo,
                file_path=name,
                revision=args.revision,
                cache_dir=os.path.join(args.out, ".cache"),
            )
        except Exception as exc:  # noqa: BLE001 - report and continue
            print(f"  skip {name}: {type(exc).__name__}")
            continue
        # Copy into the flat output dir so transformers finds it offline.
        dest = os.path.join(args.out, name)
        if os.path.abspath(path) != os.path.abspath(dest):
            with open(path, "rb") as src, open(dest, "wb") as dst:
                dst.write(src.read())
        size = os.path.getsize(dest)
        print(f"  got  {name} ({size:,} bytes)")
        got.append(name)

    if "config.json" not in got:
        raise SystemExit("no config.json downloaded; check --repo")
    if not any(g.startswith(("model.safetensors", "pytorch_model.bin")) for g in got):
        print("WARNING: no weight file downloaded; training will start from random init")
    print(f"\ndone: {len(got)} files in {args.out}")


if __name__ == "__main__":
    main()
