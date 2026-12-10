---
title: "Sheeled Guardrails on LiteLLM AI Gateway"
sidebar_label: "Sheeled"
description: "Enforce African data-protection and cross-border transfer rules on the LiteLLM AI Gateway: detect African PII in prompts and responses, and block or redact transfers per country."
---

import Tabs from '@theme/Tabs';
import TabItem from '@theme/TabItem';

# Sheeled

[Sheeled](https://github.com/boyeesu/sheeled) integrates with [LiteLLM Proxy](https://docs.litellm.ai) via the [Generic Guardrail API](https://docs.litellm.ai/docs/adding_provider/generic_guardrail_api), enforcing African data-protection and cross-border transfer rules on LLM traffic.

- **African PII Detection**: national IDs, tax numbers, payment identifiers, phone formats, person names and postal addresses for eleven jurisdictions
- **Cross-Border Transfer Enforcement**: allow, block, or redact based on where the payload is going, evaluated offline as embedded Rego policy
- **Data Localisation**: honour jurisdictions that forbid export outright, such as Ethiopia
- **Response Scanning**: catch personal data the model echoes back, not just what the caller sends
- **Auditable Decisions**: a hash-chained, Ed25519-signed log of decisions that stores entity kinds and spans, never raw personal data

Sheeled is self-hosted and stateless per call, and never sends prompt content anywhere except the upstream you configure.

## Quick Start

### 1. Run Sheeled

Sheeled runs as a sidecar next to your LiteLLM gateway. There is no hosted endpoint — `api_base` below is your own service.

```bash
docker run -p 8081:8081 ghcr.io/boyeesu/sheeled:latest --origin NG --destination KE
```

`--origin` is the jurisdiction the data is being processed in; `--destination` is the default jurisdiction it is being sent to.

### 2. Configure LiteLLM

Create or update your `config.yaml`:

```yaml
model_list:
  - model_name: {{openai_large}}
    litellm_params:
      model: openai/{{openai_large}}
      api_key: os.environ/OPENAI_API_KEY

guardrails:
  - guardrail_name: sheeled-africa
    litellm_params:
      guardrail: generic_guardrail_api
      mode: [pre_call, post_call]
      api_base: http://sheeled:8081
      unreachable_fallback: fail_closed
      extra_headers:
        - x-sheeled-destination
        - x-sheeled-origin
```

:::warning[Important]
- The value `guardrail: generic_guardrail_api` must not be changed. This is the LiteLLM built-in guardrail type. However, you can customize the `guardrail_name` to any value you prefer.
- `extra_headers` is required for per-request jurisdiction to work. LiteLLM forwards a caller's header *by value* only when the name is listed; every other header arrives as the literal string `"[present]"`, which Sheeled ignores. Without this list, every request falls back to the server's `--destination` default.
:::

### 3. Start LiteLLM Proxy

```bash
litellm --config config.yaml --port 4000
```

### 4. Test the Integration

Send a prompt containing a Nigerian national ID, with a Kenyan destination:

```bash
curl -X POST "http://localhost:4000/v1/chat/completions" \
  -H "Content-Type: application/json" \
  -H "Authorization: Bearer $LITELLM_MASTER_KEY" \
  -H "x-sheeled-destination: KE" \
  -d '{
    "model": "{{openai_large}}",
    "messages": [{"role": "user", "content": "Customer NIN 13478900989"}]
  }'
```

The request is blocked, because Nigeria's NDPA requires a lawful basis to transfer personal data to Kenya:

```json
{
  "error": {
    "message": "no lawful basis for transfer",
    "type": "invalid_request_error",
    "code": "400"
  }
}
```

Change the destination to `NG` (domestic processing) and the same request passes with `action: NONE`.

## Prerequisites

Before you begin, ensure you have:

1. **A running Sheeled instance**: see [Quick start](https://github.com/boyeesu/sheeled#quick-start) (Docker, a prebuilt binary, npm, or `cargo build --release`)
2. **LiteLLM Proxy**: install and configure LiteLLM proxy
3. **A destination jurisdiction**: where your model traffic goes, which is what the transfer decision turns on

## Guardrail Modes

Sheeled supports all three execution modes:

| Mode | When It Runs | What It Guards | Use Case |
|------|-------------|----------------|----------|
| **`pre_call`** | Before LLM call | Caller input | Block unlawful transfers before data leaves the country |
| **`during_call`** | Parallel with LLM call | Caller input | Lower latency, blocking only |
| **`post_call`** | After LLM response | Full conversation context | Catch personal data the model echoes back |

:::tip[Recommended]
Use `[pre_call, post_call]` for complete protection. Sheeled is bidirectional: a model that returns a customer's account number is the same incident as a caller sending one.
:::

`during_call` runs in parallel with the model call, so it blocks reliably but cannot rewrite content. It is the wrong choice when you want redaction — use `pre_call`.

## Configuration Reference

### Core Parameters

| Parameter | Description |
|-----------|-------------|
| `guardrail` | Must be `generic_guardrail_api` (do not change this value) |
| `api_base` | Your Sheeled instance, e.g. `http://sheeled:8081`. LiteLLM appends `/beta/litellm_basic_guardrail_api` itself |
| `mode` | `pre_call`, `post_call`, or both |
| `extra_headers` | Must include `x-sheeled-destination` and `x-sheeled-origin` for per-request jurisdiction |
| `unreachable_fallback` | `fail_closed` (default). Sheeled is a security control; leave fail-closed in production |
| `fail_on_error` | `true` (default). Set to `false` only if you accept a complete bypass on guardrail failure |

### Per-Request Jurisdiction

Set a default at startup with `--origin` and `--destination`, or override per request with headers the client sends on its normal API call:

```
x-sheeled-destination: KE
x-sheeled-origin: ZA
```

This is what makes one Sheeled instance usable for a multi-country deployment: the policy bundle consulted depends on where the data is being processed *from* as well as where it is going. Requires `extra_headers` as shown above.

### Enforcement Modes

Sheeled's `--enforcement` flag decides what happens when policy denies a transfer:

| Value | Behaviour | Sheeled's action |
|-------|-----------|------------------|
| `block` (default) | Reject the request | `BLOCKED` |
| `redact` | Allow, with personal data replaced | `GUARDRAIL_INTERVENED` |
| `observe` | Log the decision, allow unchanged | `NONE` |

For a shadow rollout, start with `--enforcement observe` plus `unreachable_fallback: fail_open`, then tighten.

## What Sheeled Returns

```json
{
  "action": "NONE" | "BLOCKED" | "GUARDRAIL_INTERVENED",
  "blocked_reason": "no lawful basis for transfer",
  "block_detail": {
    "code": "SHEELED_NO_LAWFUL_BASIS",
    "summary": "no lawful basis for transfer",
    "transfer": { "from": "NG", "to": "KE" },
    "entities": ["NG_NIN"],
    "remedies": [
      "attach a lawful basis (consent, contract necessity, or a permit) and retry",
      "redact the personal data before sending",
      "route the request to a model in the origin jurisdiction"
    ]
  },
  "texts": ["...redacted..."],
  "findings": [ { "entity": "NG_NIN", "confidence": "medium" } ]
}
```

`action: BLOCKED` makes LiteLLM reject the request. `GUARDRAIL_INTERVENED` means the returned `texts` replace the originals. `findings` and `block_detail` are Sheeled extensions that LiteLLM ignores.

:::note
LiteLLM re-raises a block as a plain `invalid_request_error` carrying only the human `message`, so `block_detail` does not reach the client through the gateway. To give an agent the structured reason — a stable `code`, the transfer pair, the offending entity kinds, and remedies to try in order — call Sheeled's native OpenAI-compatible proxy (`POST /v1/chat/completions`) instead, or read it from `GET /audit`.
:::

## Detected Jurisdictions

Sheeled ships detection and policy packs for eleven African jurisdictions. Regulators there move fast, and Sheeled encodes rules which may change — always verify against primary legal text and current regulator guidance.

Sheeled is not legal advice. It is a technical control. See the [compliance disclaimer](https://github.com/boyeesu/sheeled/blob/main/docs/compliance/disclaimer.md).
