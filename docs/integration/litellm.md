# Integrating with LiteLLM

Sheeled implements LiteLLM's **Generic Guardrail API**, so no LiteLLM code
changes are needed.

## 1. Run Sheeled

Sheeled is self-hosted — it never sends prompt content anywhere except the
upstream you configure, which is what makes it usable under African data
localisation rules. Run it as a sidecar to your LiteLLM gateway:

```sh
sheeled-server --bind 0.0.0.0:8081 --origin NG
```

There is no hosted endpoint to point at, by design. `api_base` in the next step
is your own service.

## 2. Point LiteLLM at it

In your `config.yaml`:

```yaml
guardrails:
  - guardrail_name: "sheeled-africa"
    litellm_params:
      guardrail: generic_guardrail_api
      mode: [pre_call, post_call]   # also: during_call
      api_base: "http://sheeled:8081"
      # optional: fail_open | fail_closed
      unreachable_fallback: fail_closed
      extra_headers:
        - x-sheeled-destination
        - x-sheeled-origin
```

LiteLLM appends `/beta/litellm_basic_guardrail_api` to `api_base` itself, which
is the path Sheeled serves.

`mode` is a list. `pre_call` guards what the caller sends; `post_call` guards
what the model returns. Sheeled is bidirectional — a model that echoes a
customer's account number back is the same incident as a caller sending one — so
both are worth having. `during_call` runs in parallel with the model call: it
blocks reliably but cannot rewrite content, so it is the wrong choice when you
want `--enforcement redact`.

## 3. Choosing a destination jurisdiction

The transfer decision depends on where the payload is going. Set a default at
startup:

```sh
sheeled-server --origin NG --destination KE
```

or per request with a header:

```
x-sheeled-destination: KE
x-sheeled-origin: ZA
```

**`extra_headers` is required for the per-request headers to work.** LiteLLM
forwards a caller's header to a guardrail *by value* only when the name is
listed there; every other header arrives as the literal string `"[present]"`,
which Sheeled ignores. Leave it out and each request falls back to the server's
`--destination` default. The client then sets the header on its normal API call
and LiteLLM passes it through — no proxy rule needed.

`x-sheeled-origin` matters on a shared gateway: one Sheeled instance serves
traffic that originates in several countries, and the policy bundle consulted
depends on where the data is being processed *from*, not just where it is going.

## What the endpoint returns

```json
{
  "action": "NONE" | "BLOCKED" | "GUARDRAIL_INTERVENED",
  "blocked_reason": "no lawful basis for transfer",
  "block_detail": {
    "code": "SHEELED_NO_LAWFUL_BASIS",
    "summary": "no lawful basis for transfer",
    "transfer": { "from": "NG", "to": "KE" },
    "entities": ["NG_NIN"],
    "rule": null,
    "remedies": [
      "attach a lawful basis (consent, contract necessity, or a permit) and retry",
      "redact the personal data before sending (sheeled --enforcement redact)",
      "route the request to a model in the origin jurisdiction"
    ]
  },
  "texts": ["...redacted..."],
  "structured_messages": [ ... ],
  "findings": [ { "entity": "NG_NIN", "confidence": "medium", ... } ]
}
```

`action: BLOCKED` makes LiteLLM reject the request. `GUARDRAIL_INTERVENED`
means the returned `texts` / `structured_messages` replace the originals.
`findings` is a Sheeled extension that LiteLLM ignores; it makes decisions
auditable.

### Telling the caller *why* — and what to do

`blocked_reason` is the human string a gateway prints. **`block_detail` is for
the caller** — a client, an agent, or an LLM — to act on without parsing prose:

- **`code`** — a stable, machine-readable value to branch on. Current codes:
  `SHEELED_NO_LAWFUL_BASIS`, `SHEELED_INADEQUATE_DESTINATION`,
  `SHEELED_SPECIAL_CATEGORY_TRANSFER`, `SHEELED_LOCALISATION_REQUIRED`, and
  `SHEELED_BLOCKED` (fallback). Treat an unknown code as "blocked".
- **`transfer`** — the jurisdiction pair the decision concerns (`from`, and
  `to` when a destination was supplied).
- **`entities`** — the entity kinds that triggered the block, so an agent can
  tell a NIN from an email address.
- **`remedies`** — the levers the caller actually has, most-preferred first.
  An agent can try them in order: attach a basis, redact, or route in-region.

> **Gateway caveat (LiteLLM).** Sheeled returns `block_detail` to the gateway,
> but LiteLLM re-raises a block as a plain `invalid_request_error` carrying only
> the human `message` — it drops `block_detail` before the client sees it. To
> give an agent the structured reason, call Sheeled's **native OpenAI-compatible
> proxy** (`POST /v1/chat/completions`) instead, which returns the full
> `error.block_detail`, or read it from `GET /audit`. This is a LiteLLM
> limitation, not a Sheeled one.


## Failure modes

Sheeled returns `NONE` quickly when it finds nothing. If Sheeled is unreachable,
behaviour is LiteLLM's `unreachable_fallback` — `fail_closed` by default. For a
shadow rollout, start with `fail_open` plus Sheeled's `--enforcement observe`.

Two settings, not one, control this, and they compose:

- `unreachable_fallback: fail_closed` (default) covers the guardrail endpoint
  being **unreachable** — connection failure, timeout, or a 502/503/504 from an
  intermediary.
- `fail_on_error: true` (default) is the broader control: **any** guardrail
  error blocks, including a non-2xx response or a malformed body.

Leave both at their defaults in production. Sheeled is a security control, and
`fail_on_error: false` is a complete bypass — any failure of either service lets
the request through unguarded. Only a valid Sheeled verdict can act on a
request.

Because Sheeled is stateless per call, `num_retries: 1` is safe here and worth
setting: it resends a check that timed out, rather than failing a request whose
verdict was lost in transit.

## Verified against a live gateway

The integration was exercised end to end against a running LiteLLM (v1.114),
with Sheeled (built from source) as the guardrail and **nine real models**
through OpenRouter — `gpt-4o-mini`, `gpt-4.1-mini`, `claude-haiku`,
`claude-sonnet`, `gemini-flash`, `llama-3.3-70b`, `mistral-small`,
`deepseek-chat`, `qwen-2.5-72b` — plus a controllable mock upstream.

**126 / 126 checks passed**, no failures on any model:

| Check | Calls | Expectation | Result |
|---|---|---|---|
| Cross-border PII, one fixture per jurisdiction (NG, KE, ZA, GH, EG, RW, MA, SN, ET, TZ, UG) | 11 per model | **block** at `pre_call`, no basis | ✅ |
| Request carries PII, `pre_call` guardrail | 1 per model | block | ✅ |
| Clean request through `pre_call`, upstream then answers | 1 per model | allow | ✅ |
| No guardrail at all (control) | 1 per model | allow | ✅ |
| Same PII, **domestic** transfer (destination == origin) | 11 (on the mock) | allow | ✅ |

Guardrail-stage behaviour (`pre_call` vs `post_call`, PII in request vs
response) is exercised against the **mock** upstream, because response-side
guarding needs an upstream that will return PII on request (the mock's
`INJECT_PII` directive). A real model answers normally, so its reply has no PII
to catch; the real-model run therefore covers the request-side stages.

Latency on the real run: a **block is decided in ~14 ms** (median), before the
model is ever called — the guardrail never adds model latency to a blocked
request. An **allowed** call is bounded by the upstream (median ~5 s, max
~16.5 s across the nine providers), i.e. the guardrail's own overhead is not
what dominates.

The harness that produced these numbers is `benchmark.py` in the
`sheeled-gateway-test` stack (not part of this repository). It is a validation
artifact, not product code.

