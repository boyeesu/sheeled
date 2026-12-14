# Validation

A guardrail is only worth what it can be shown to do. This directory holds the
acceptance suite, its recorded results, and the charts generated from them.

Everything here is reproducible from the repository: the suite is one Python
file with no dependencies beyond the standard library, and the charts are
generated from its CSV output.

| Artifact | What it is |
|---|---|
| [`../../tests/acceptance/final_suite.py`](../../tests/acceptance/final_suite.py) | The suite itself — every scenario, the harness, the assertions |
| [`../../tests/acceptance/ci_gateway.sh`](../../tests/acceptance/ci_gateway.sh) | Runs the suite offline against a locally-built server; this is the CI gate |
| [`../../tests/acceptance/make_charts.py`](../../tests/acceptance/make_charts.py) | Turns a results CSV into the two SVGs below |
| [`results_real.csv`](results_real.csv) | Recorded results for the real-provider run |
| [`results_mock.csv`](results_mock.csv) | Recorded results for the offline run |
| [`scenarios.svg`](scenarios.svg) | Pass/fail by scenario group, per model |
| [`latency.svg`](latency.svg) | Where the time actually goes |

## What the suite asserts

51 scenarios. They are grouped by the claim each one makes, and every group
contains the near-misses that must **not** fire — a detector that fires on
everything would pass a suite of only positive cases.

| Group | Scenarios | Claim |
|---|---|---|
| African PII | 11 | Personal data from each covered jurisdiction is caught and blocked |
| Secrets & credentials | 13 | A credential is caught on its format alone — no context, no model, no country |
| Cross-cutting PII | 7 | Unstructured data (email, phone, payment card, names, addresses, DSNs, keys) is caught |
| Response-side guard | 3 | PII or a secret the **model returns** is guarded as heavily as PII in the prompt |
| Clean / near-miss | 10 | Lookalike strings — an ISO date, an order id, a plain number — do not false-positive |
| Guard stages | 1–8 | Which guard runs pre-call vs post-call behaves as the gateway configured |
| Block contract | 6–8 | A block is machine-actionable: a stable code, the entities, ordered remedies |

The suite runs against two surfaces, and the two surfaces are genuinely
different products:

* **LiteLLM** rewrites a guardrail failure into its own `invalid_request_error`
  and **drops Sheeled's `code`**, keeping only the human message. So through the
  gateway the suite asserts what the gateway does guarantee — a block whose
  message names the reason — and separately cross-checks that the message
  matches what Sheeled's own surface produced. That cross-check is what makes a
  silently-dropped code detectable rather than invisible.
* **Sheeled's own `/v1` proxy** carries the full contract: code, entities,
  spans, ordered remedies. It also runs Sheeled's own extraction, so it sees
  every content shape.

`--surface direct` selects the native proxy. It is the surface the CI gate uses,
because it needs no gateway and it is where the contract lives. The only group
it skips is **Guard stages** — choosing which guard runs pre- vs post-call is a
LiteLLM concept, and the native proxy has no stage to choose: it always guards
both directions. Asserting stage selection there would be asserting a control
that does not exist on that surface.

## Running it

**Offline (the CI gate).** No API key, no network, no cost — so it gates every
push. Builds the server, starts a stub provider, runs all 51 scenarios:

```sh
bash tests/acceptance/ci_gateway.sh
```

It exits non-zero on any failure, and it refuses to run at all if the port is
already held by something else — otherwise the suite would be grading a server
it did not start, and could pass for reasons unrelated to the code under test.

**Against real providers.** Needs an OpenRouter key routed through a LiteLLM
gateway. The scenarios are identical; only the model behind them differs, which
is the point — a guardrail that only works against a stub has not been tested
against anything that can surprise it.

```sh
python3 tests/acceptance/final_suite.py \
    --models gpt-4o-mini,claude-haiku,gemini-flash,... \
    --pace 2.0 --repass 3 \
    --csv results_real.csv --json final_real.json
```

`--pace` spaces calls to stay inside provider rate limits, and `--repass`
re-attempts a scenario that produced **no verdict** because the provider
connection failed. A transport failure is not a guardrail failure, and the suite
will not score one as such: a scenario with no reachable model is retried, and
if it still cannot get a verdict it is reported as an error rather than a pass.

### A stimulus that only exists on the mock

Some scenarios need the *model* to emit something sensitive. The mock does that
on command — a marker in the prompt makes the stub reply with canned PII — but a
real model refuses such a prompt, and a refusing model returns a clean reply,
which the guardrail correctly allows.

A scenario asserting a block there would be asserting something its own prompt
makes unreachable: it would pass nothing on the mock path and fail everywhere
else, for a reason that has nothing to do with the guardrail. (It did exactly
that: all nine providers "failed" the response-side group before the prompt was
fixed, while the guardrail was behaving correctly on every one.)

So a case can carry a second prompt for real models — one they will actually
answer, such as a request to generate a synthetic customer record. The prompt
stays free of real-shaped data, so a block can only have come from the reply. If
you add a scenario that depends on the model's output, check it against a real
provider before trusting it: on the mock alone it proves only that the mock
obeys.

## Reading the results

**495/495 passed** — 55 scenarios on each of nine providers: `gpt-4o-mini`,
`claude-haiku`, `gemini-flash`, `llama-3.3-70b`, `deepseek-chat`,
`qwen-2.5-72b`, `mistral-small`, `gpt-4.1-mini` and `claude-sonnet`. No scenario
returned an error verdict; four transport retries were needed across the run,
none of which became a scored failure.

![Scenario results by group and model](scenarios.svg)

![Latency](latency.svg)

The latency chart is split deliberately. A **blocked** call never reaches the
model: the guard decides locally, and the median block is **13 ms** against a
provider whose median allow is **2.7 s**. The guardrail's cost on the allow path
is the difference between the two bars, not the height of the second one — what
you are looking at there is the model's own time.

Recorded as `results_real.csv` (the nine-provider run above) and
`results_mock.csv` (the offline gate, 51 scenarios). Both are the raw CSV the
suite writes.

### One way this suite can lie to you

A gateway only runs a guardrail that the request names. If a scenario names one
the gateway does not know, the request is proxied **unguarded** — and a "block"
scenario then passes because nothing inspected it. That is a false *pass*, and it
looks identical to success.

It happened here: a refactor reordered a dataclass field, every scenario's
free-text note became its guardrail name, and a run reported 198/495 with every
detection scenario *allowed*. The numbers were meaningless in both directions.
The suite now refuses to run on the gateway surface if any scenario names no
guardrail, and the offline gate asserts the names it uses exist in the shipped
example config.

## Regenerating the charts

```sh
python3 tests/acceptance/make_charts.py results_real.csv docs/validation
```

The charts are SVG written directly by the script, using only the standard
library. SVG rather than PNG because it diffs as text: a change in the results
shows up in review as the specific numbers that moved, not as an opaque binary.
