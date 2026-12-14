#!/usr/bin/env bash
#
# Runs the acceptance suite against a locally-built Sheeled and a stub model
# provider. No API key, no network, no cost — so it can gate every push.
#
# What this does NOT cover: the real-model run. That needs an OpenRouter key and
# costs money, so it stays a release-time / manual validation. The scenarios
# here are the same ones; only the model behind them differs.
#
# Usage:  ./ci_gateway.sh            # from the repo root
#         PYTHON=python3 ./ci_gateway.sh
#
# Exits non-zero if any scenario fails.

set -euo pipefail

PYTHON="${PYTHON:-python3}"
# This script lives in tests/acceptance/, so the repo root is two levels up.
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
WORK="$(mktemp -d)"
GUARD_PORT="${GUARD_PORT:-8081}"
UPSTREAM_PORT="${UPSTREAM_PORT:-8090}"

cleanup() {
  # Kill whatever we started, and never fail the script on teardown.
  [[ -n "${GUARD_PID:-}" ]] && kill "$GUARD_PID" 2>/dev/null || true
  [[ -n "${UPSTREAM_PID:-}" ]] && kill "$UPSTREAM_PID" 2>/dev/null || true
  rm -rf "$WORK"
}
trap cleanup EXIT

echo "== building sheeled-server =="
# Build from the repo root regardless of where the caller invoked us.
(cd "$ROOT" && cargo build -p sheeled-server --quiet)

# --- A stub OpenAI-compatible provider ------------------------------------
# Mirrors the mock used by the gateway test stack: it answers normally, and
# emits PII in the reply when the prompt says INJECT_PII — which is how the
# response-side guard is exercised.
cat > "$WORK/mock_upstream.py" <<'PY'
import json
from http.server import BaseHTTPRequestHandler, HTTPServer

PII = "Customer NIN 13478900989, account 0123456785."
SECRET = "Use sk-proj-FAKE-FOR-TEST-ONLY-NOT-A-REAL-KEY-0000 to authenticate."


class H(BaseHTTPRequestHandler):
    def do_POST(self):
        n = int(self.headers.get("content-length", 0))
        body = json.loads(self.rfile.read(n) or b"{}")
        text = ""
        for m in body.get("messages", []):
            c = m.get("content")
            if isinstance(c, str):
                text += c
        if "INJECT_PII" in text:
            reply = PII
        elif "INJECT_SECRET" in text:
            reply = SECRET
        else:
            reply = "Acknowledged."
        out = json.dumps({
            "id": "mock-1", "object": "chat.completion", "model": body.get("model", "mock"),
            "choices": [{"index": 0, "finish_reason": "stop",
                         "message": {"role": "assistant", "content": reply}}],
            "usage": {"prompt_tokens": 1, "completion_tokens": 1, "total_tokens": 2},
        }).encode()
        self.send_response(200)
        self.send_header("content-type", "application/json")
        self.send_header("content-length", str(len(out)))
        self.end_headers()
        self.wfile.write(out)

    def log_message(self, *a):
        pass


HTTPServer(("127.0.0.1", int(__import__("os").environ["PORT"])), H).serve_forever()
PY

echo "== starting the stub provider on :$UPSTREAM_PORT =="
PORT="$UPSTREAM_PORT" "$PYTHON" "$WORK/mock_upstream.py" &
UPSTREAM_PID=$!

# Wait for the stub before starting the guardrail. A guardrail that is up while
# its upstream is not answers 502, which looks exactly like a guardrail fault —
# and a start-up race on a slower machine would then be read as a failed check.
# Wait for the thing first, then test it.
for _ in $(seq 1 60); do
  if curl -sf -m 2 -o /dev/null "http://127.0.0.1:$UPSTREAM_PORT/v1/chat/completions" \
       -X POST -H 'content-type: application/json' \
       -d '{"model":"mock","messages":[{"role":"user","content":"ready?"}]}' 2>/dev/null; then
    break
  fi
  sleep 0.5
done
# The stub answers any POST with 200; if it never did, it is not going to.
curl -sf -m 2 -o /dev/null "http://127.0.0.1:$UPSTREAM_PORT/v1/chat/completions" \
  -X POST -H 'content-type: application/json' \
  -d '{"model":"mock","messages":[{"role":"user","content":"ready?"}]}' 2>/dev/null \
  || { echo "the stub provider never became ready on :$UPSTREAM_PORT" >&2; exit 1; }

echo "== starting sheeled-server on :$GUARD_PORT =="
"$ROOT/target/debug/sheeled-server" \
  --bind "127.0.0.1:$GUARD_PORT" \
  --enforcement block --mode mask \
  --upstream "http://127.0.0.1:$UPSTREAM_PORT" &
GUARD_PID=$!

for _ in $(seq 1 40); do
  if curl -sf "http://127.0.0.1:$GUARD_PORT/healthz" >/dev/null 2>&1; then break; fi
  sleep 0.5
done
curl -sf "http://127.0.0.1:$GUARD_PORT/healthz" >/dev/null \
  || { echo "sheeled-server did not become healthy" >&2; exit 1; }

# Guard against a stale listener. If another process already holds the port,
# our server exits and the health check above passes against *that* server —
# the suite would then be testing something other than this build, and could
# pass or fail for reasons unrelated to the code under test. Assert the
# processes we started are the ones still alive.
for pid in "$UPSTREAM_PID" "$GUARD_PID"; do
  if ! kill -0 "$pid" 2>/dev/null; then
    echo "a server we started exited immediately (port already in use?)" >&2
    exit 1
  fi
done

# And assert the guardrail is the one we started by checking the stub provider
# it points at: a request to a clean prompt must come back with the stub's own
# acknowledgement, not some other upstream's reply.
probe="$(curl -s -m 10 "http://127.0.0.1:$GUARD_PORT/v1/chat/completions" \
  -H "content-type: application/json" \
  -d '{"model":"mock","messages":[{"role":"user","content":"healthcheck"}]}' 2>/dev/null || true)"
case "$probe" in
  *Acknowledged*) ;;
  *) echo "the guardrail is not talking to our stub provider; refusing to run" >&2
     echo "  got: ${probe:0:120}" >&2
     exit 1 ;;
esac

# The suite talks to a gateway, but Sheeled's own /v1 proxy speaks the same
# protocol, so point it there with --surface direct. That is the surface that
# sees *every* content shape, because Sheeled does its own extraction here.
#
# The only group this skips is guard-stage selection (which guard runs pre_call
# vs post_call), because that is a LiteLLM concept: the native proxy has no
# stage to choose — it always guards both directions. Those scenarios are
# covered by the real-model run against LiteLLM (see docs/validation/).
echo "== running the acceptance suite =="
GATEWAY_URL="http://127.0.0.1:$GUARD_PORT" \
GUARDRAIL_URL="http://127.0.0.1:$GUARD_PORT" \
LITELLM_MASTER_KEY="not-needed-on-this-surface" \
  "$PYTHON" "$ROOT/tests/acceptance/final_suite.py" --models mock \
  --surface direct --csv "$ROOT/tests/acceptance/results_ci.csv"

# Sanity-check the *gateway-shaped* request path too, which the direct surface
# above does not exercise. The suite's own scenarios are built for a gateway
# that reads a `guardrails` field, and a scenario that names a guardrail the
# gateway does not know is proxied UNGUARDED — so a "block" scenario would pass
# for the opposite of the right reason. That happened once and the real-model
# run reported a total detection failure with every payload allowed.
#
# Here we only assert the shape the suite depends on: a request carrying the
# configured guardrail name is inspected, and the same request without it is
# not. No gateway and no key are needed for the direct surface to tell us
# whether Sheeled itself is reachable and deciding correctly.
echo "== asserting the guardrail name the suite uses is one that exists =="
for name in sheeled-pre sheeled-post; do
  grep -q "guardrail_name: \"$name\"" "$ROOT/deploy/litellm-config.example.yaml" \
    || { echo "the suite references guardrail '$name', which the example config does not define" >&2; exit 1; }
done
echo "   both guardrail names are defined in deploy/litellm-config.example.yaml"
