# Path B: a built-in provider PR (defer this)

Reference for turning Sheeled into a first-class LiteLLM guardrail, which adds
dashboard discovery and removes the need for users to hand-write
`guardrail: generic_guardrail_api`.

**Do not open this PR first.** Land the docs PR (Path A) and the integration is
already usable. Path B requires signing LiteLLM's CLA, passing `make lint`, a
unit test in `tests/unit/proxy/guardrails/`, and pasted end-to-end curl proof —
a lot of process for discoverability that the docs page already provides.
Pillar Security is listed with a docs page and no provider code at all.

## Files to add

Mirror `litellm/proxy/guardrails/guardrail_hooks/pillar/`, which is the closest
shape to Sheeled: a self-contained HTTP provider that returns a verdict.

| File | Purpose |
| --- | --- |
| `litellm/proxy/guardrails/guardrail_hooks/sheeled/__init__.py` | `initialize_guardrail` plus the two registries |
| `litellm/proxy/guardrails/guardrail_hooks/sheeled/sheeled.py` | the `SheeledGuardrail` class |
| `litellm/types/proxy/guardrails/guardrail_hooks/sheeled.py` | `SheeledGuardrailConfigModel` |
| `tests/unit/proxy/guardrails/test_sheeled_guardrails.py` | at least one mocked test |
| `litellm/ui/litellm-dashboard/public/assets/logos/sheeled.*` | dashboard logo |

## Files to edit

- `litellm/types/guardrails.py` — add `SHEELED = "sheeled"` to
  `SupportedGuardrailIntegrations` (adjacent to `PILLAR = "pillar"`, around
  line 116), and register `SheeledGuardrailConfigModel` in the
  `GuardrailConfigModel` union around line 1445.
- `litellm/ui/litellm-dashboard/src/app/(dashboard)/guardrails/_components/guardrail_info_helpers.tsx`
  — import the logo and add it to `guardrailLogoMap`.

## Design notes

**Return the verdict, do not reimplement policy.** Sheeled already speaks the
Generic Guardrail API contract; the provider class should be a thin transport
that posts the same body and maps the response. Duplicating jurisdiction logic
in Python would put the compliance rules in two places, and the Rust engine is
the tested one.

**Two config knobs are worth surfacing in the UI**, because they are the ones
operators actually set:

- `origin` / `destination` — jurisdiction defaults, so a deployment does not
  need to run `sheeled-server` with flags that the gateway cannot see.
- `enforcement` — `block`, `redact`, or `observe`, mapping onto the existing
  action handling.

**Do not invent an API key field.** Sheeled is on-prem and unauthenticated by
design today; a self-hosted `api_base` is the whole configuration. Pillar's
config model has `api_key` because Pillar is SaaS. Adding a cosmetic key field
would be misleading.

**Reuse the `block_detail` work.** LiteLLM drops `block_detail` on a block. A
built-in provider is the one place it could be preserved into the response, so
if this PR is ever opened, that is the strongest argument for it — it would give
agents the machine-actionable reason through the gateway rather than forcing
them onto Sheeled's native proxy.

## Proof to paste

LiteLLM requires real output, not pytest results. Reuse the commands in
`../litellm-pr/README.md`'s verification table, run against a live proxy started
with the new provider configured, and include both the blocked `NG` → `KE` case
and the allowed `NG` → `NG` case.
