# Acceptance tests

The behavioural suite for Sheeled: 63 scenarios that assert what the guardrail
actually does, and the harnesses that run it.

| File | Role |
|---|---|
| `final_suite.py` | The suite. Scenarios, HTTP harness, assertions, CSV/JSON output. Stdlib only. |
| `ci_gateway.sh` | Builds the server, starts a stub provider, runs the suite offline. **The CI gate.** |
| `make_charts.py` | Renders a results CSV into the SVGs in `docs/validation/`. |
| `.env.example` | Copy to `.env` to point the suite at a real gateway. |

## Quick start

```sh
bash tests/acceptance/ci_gateway.sh          # offline, no key, no cost, exits non-zero on failure
```

## Against real providers

Needs a LiteLLM gateway routing to real models. See `.env.example`:

```sh
cd tests/acceptance
cp .env.example .env        # fill in GATEWAY_URL and LITELLM_MASTER_KEY
python3 final_suite.py \
    --models gpt-4o-mini,claude-haiku,gemini-flash \
    --pace 2.0 --repass 3 \
    --csv results_real.csv
```

Recorded results, the method, and the charts are in
[`../../docs/validation/`](../../docs/validation/README.md).

## Two surfaces

The suite can run against either the LiteLLM gateway (`--surface litellm`, the
default) or Sheeled's own `/v1` proxy (`--surface direct`). They answer
differently and the suite asserts the right thing at each — see
[the validation doc](../../docs/validation/README.md#what-the-suite-asserts).

Scripts here are excluded from `cargo` and linted only as far as Python syntax;
they are deliberately dependency-free so a contributor can run the gate with a
stock interpreter.
