# Integrating with LiteLLM

Sheeled implements LiteLLM's **Generic Guardrail API**, so no LiteLLM code
changes are needed.

## 1. Run Sheeled

```sh
sheeled-server --bind 0.0.0.0:8081 --origin NG
```

## 2. Point LiteLLM at it

In your `config.yaml`:

```yaml
guardrails:
  - guardrail_name: "sheeled-africa"
    litellm_params:
      guardrail: generic_guardrail_api
      mode: "pre_call"            # also: during_call, post_call
      api_base: "http://sheeled:8081"
      # optional: fail_open | fail_closed
      unreachable_fallback: fail_closed
```

LiteLLM appends `/beta/litellm_basic_guardrail_api` to `api_base` itself, which
is the path Sheeled serves.

## 3. Choosing a destination jurisdiction

The transfer decision depends on where the payload is going. Set a default at
startup:

```sh
sheeled-server --origin NG --destination KE
```

or per request with a header:

```
x-sheeled-destination: KE
```

(In a LiteLLM deployment, the header can be injected by the client or by a
small proxy rule; a first-class deployment-config option is planned.)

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
