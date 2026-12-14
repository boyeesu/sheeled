# Integrating with LiteLLM

Sheeled implements LiteLLM's **Generic Guardrail API**, so no LiteLLM code
changes are needed.

## 1. Run Sheeled

Sheeled is self-hosted — it never sends prompt content anywhere except the
upstream you configure. Run it as a sidecar to your LiteLLM gateway:

```sh
sheeled-server --bind 0.0.0.0:8081 --enforcement block
```

There is no hosted endpoint to point at, by design. `api_base` in the next step
is your own service.

## 2. Point LiteLLM at it

In your `config.yaml`:

```yaml
guardrails:
  # One entry per hook: LiteLLM rejects a single guardrail declaring both modes.
  - guardrail_name: "sheeled-pre"
    litellm_params:
      guardrail: generic_guardrail_api
      mode: "pre_call"
      api_base: "http://sheeled:8081"
      # optional: fail_open | fail_closed
      unreachable_fallback: fail_closed

  - guardrail_name: "sheeled-post"
    litellm_params:
      guardrail: generic_guardrail_api
      mode: "post_call"
      api_base: "http://sheeled:8081"
      unreachable_fallback: fail_closed
```

Then name the ones you want on each request:

```json
{ "model": "gpt-4o-mini",
  "guardrails": ["sheeled-pre", "sheeled-post"],
  "messages": [ ... ] }
```

LiteLLM appends `/beta/litellm_basic_guardrail_api` to `api_base` itself, which
is the path Sheeled serves.

A request that names **no** guardrail is proxied **unguarded** unless an entry
sets `default_on: true`. That is the single easiest way to build a deployment
that looks protected and is not, so if you are not opting in per request, set
`default_on: true` and verify with a payload that should block.

`pre_call` guards what the caller sends; `post_call` guards what the model
returns. Sheeled is bidirectional — a model that echoes a customer's account
number back is the same incident as a caller sending one — so both are worth
having. `during_call` runs in parallel with the model call: it blocks reliably
but cannot rewrite content, so it is the wrong choice when you want
`--enforcement redact`.

There are no Sheeled-side headers or flags to configure: the guard decides
purely from what it finds in the payload, so the same instance serves every
caller and every model.

## What the endpoint returns

```json
{
  "action": "NONE" | "BLOCKED" | "GUARDRAIL_INTERVENED",
  "blocked_reason": "African personal data was detected",
  "block_detail": {
    "code": "SHEELED_PII_DETECTED",
    "summary": "African personal data was detected",
    "entities": ["NG_NIN"],
    "remedies": [
      "redact the personal data before sending (sheeled --enforcement redact)",
      "remove the identifier, or replace it with a synthetic value the model can use"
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
  `SHEELED_PII_DETECTED`, `SHEELED_SECRET_DETECTED`, and `SHEELED_BLOCKED` (the
  fallback for a block that maps to no known code). Treat an unknown code as
  "blocked". A credential outranks personal data: when both are present the code
  is `SHEELED_SECRET_DETECTED`, because a key in a prompt is already compromised.
- **`entities`** — the entity kinds that triggered the block, so an agent can
  tell a NIN from an email address.
- **`remedies`** — machine-actionable next steps, most-preferred first. For PII
  that is redact-or-remove; for a credential it is remove-and-rotate.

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

The integration is exercised end to end against a running LiteLLM, with Sheeled
(built from source) as the guardrail and real models behind OpenRouter, plus a
controllable mock upstream that can be made to return PII on request.

The suite that does this is [`tests/acceptance/final_suite.py`](../../tests/acceptance/final_suite.py);
the recorded run and its charts are in [`docs/validation/`](../validation/README.md).
It asserts, per model:

| Check | Expectation |
|---|---|
| African personal data, one fixture per jurisdiction (NG, KE, ZA, GH, EG, RW, MA, SN, ET, TZ, UG) | **block** |
| Credentials, one per format family | **block** |
| Cross-cutting PII (email, phone, card, DSN, private key, JWT) | **block** |
| Clean text and lookalikes (ISO date, order id, bare digits, UUID) | **allow** |
| Request carries PII, `pre_call` guardrail | block |
| No guardrail at all (control) | allow |

Guardrail-**stage** behaviour (`pre_call` vs `post_call`, PII in the request vs
in the reply) needs an upstream that will return PII on demand, which only the
mock does — a real model answers normally, so its reply has nothing to catch.
Those scenarios therefore run against the mock.

Read the numbers from `docs/validation/results_real.csv` rather than from this
page: they are regenerated by re-running the suite, and a figure copied into
prose goes stale the next time the suite changes.


