#!/bin/zsh
# Runs after v5 training finishes: export ONNX, then eval v5 against every
# fixture, writing a transcript to v5_eval.txt. Launched detached; the harness
# notifies on completion.
set -u
cd "$(dirname "$0")"

export HF_HUB_OFFLINE=1 TRANSFORMERS_OFFLINE=1
export PATH="$HOME/.cargo/bin:$PATH"

LOG=v5_eval.txt
: > "$LOG"

# 1. Wait for the training process to exit (poll on the pid, then confirm save).
while pgrep -f "train.py --data data --out model_v5" >/dev/null 2>&1; do
  sleep 60
done
echo "training process ended: $(date)" | tee -a "$LOG"

if [[ ! -f model_v5/config.json ]]; then
  echo "ERROR: model_v5/config.json missing — training did not save. Tail of log:" | tee -a "$LOG"
  tail -40 train_v5.log | tee -a "$LOG"
  exit 1
fi

echo "=== per-epoch validation (from train_v5.log) ===" | tee -a "$LOG"
LC_ALL=C grep -a -o "eval_precision': '[0-9.]*', 'eval_recall': '[0-9.]*', 'eval_f1': '[0-9.]*', 'eval_neg_fp_rate': '[0-9.]*'.*'epoch': '[0-9]*'" train_v5.log | tee -a "$LOG"

# 2. Export to ONNX.
echo "=== export_onnx ===" | tee -a "$LOG"
python3 export_onnx.py --model model_v5 --out model_v5/onnx >/dev/null 2>&1 \
  && echo "exported model_v5/onnx" | tee -a "$LOG" \
  || { echo "ERROR: export failed" | tee -a "$LOG"; exit 1; }

# 3. Build the engine-level eval harness and run every fixture.
cd ..
cargo build -p sheeled-ner --features onnx --example eval_ner 2>&1 | tail -1 >> "$LOG"

BIN=./target/debug/examples/eval_ner
run() { echo "===== $1 =====" | tee -a "$LOG"; $BIN training/model_v5/onnx "$1" ${2:-} 2>&1 | tail -9 | tee -a "$LOG"; echo | tee -a "$LOG"; }

run training/eval_long_holdout.jsonl
run training/eval_long_holdout.jsonl PERSON,ADDRESS
run training/eval_long_probe.jsonl
run training/eval_hard.jsonl
run training/eval_person_holdout.jsonl PERSON,ADDRESS

echo "ALL DONE: $(date)" | tee -a "$LOG"
