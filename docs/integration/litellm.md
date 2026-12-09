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
  "blocked_reason": "...",
  "texts": ["...redacted..."],
  "structured_messages": [ ... ],
  "findings": [ { "entity": "NG_NIN", "confidence": "medium", ... } ]
}
```

`action: BLOCKED` makes LiteLLM reject the request. `GUARDRAIL_INTERVENED`
means the returned `texts` / `structured_messages` replace the originals.
`findings` is a Sheeled extension that LiteLLM ignores; it makes decisions
auditable.

## Failure modes

Sheeled returns `NONE` quickly when it finds nothing. If Sheeled is unreachable,
behaviour is LiteLLM's `unreachable_fallback` — `fail_closed` by default. For a
shadow rollout, start with `fail_open` plus Sheeled's `--enforcement observe`.
