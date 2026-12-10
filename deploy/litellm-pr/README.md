# LiteLLM listing submission

Everything needed for the docs PR against
[`BerriAI/litellm-docs`](https://github.com/BerriAI/litellm-docs), which is where
`docs.litellm.ai` is built from. Nothing here is applied automatically — this
directory is a staging area for the PR.

## What to open

**Path A (recommended): get listed as a Generic Guardrail API integration.**

1. Post in LiteLLM's Slack `#integration-partners` channel to introduce Sheeled:
   https://litellmossslack.slack.com/ . Their
   [integration-partner page](https://docs.litellm.ai/docs/integrations/community)
   says that channel exists for this and lists "visibility for your integration
   in our documentation" as an offer. Email `ishaan@berri.ai` / `krrish@berri.ai`
   if Slack goes quiet.
2. Open a docs PR against `BerriAI/litellm-docs` with the three changes below.

This route needs no LiteLLM code, because Sheeled implements the
[Generic Guardrail API](https://docs.litellm.ai/docs/adding_provider/generic_guardrail_api).
Pillar Security is listed the same way, which makes them the closest precedent.

**Path B (heavier, optional): a built-in provider PR.** Adds dashboard
discovery, but requires signing the LiteLLM CLA, `make lint`, a unit test in
`tests/unit/proxy/guardrails/`, and pasted curl proof. Only worth it after Path A
lands. See `provider-pr.md`.

## The three changes

### 1. Add `docs/proxy/guardrails/sheeled.md`

Copy [`sheeled.md`](./sheeled.md) to `docs/proxy/guardrails/sheeled.md` in the
docs repo. It is written to their conventions: YAML frontmatter with `title`,
`sidebar_label` and `description`, a `Tabs`/`TabItem` import, `{{openai_large}}`
model placeholders, and `:::warning` / `:::tip` / `:::note` admonitions. It is
modelled on their existing `pillar_security.md`.

### 2. Register it in `sidebars.js`

In the `Guardrails` category, next to `pillar_security` so a reviewer reads the
two side by side:

```diff
           { type: "doc", id: "proxy/guardrails/pangea", customProps: { icon: "/img/integrations/pangea.png" } },
           "proxy/guardrails/pillar_security",
+          { type: "doc", id: "proxy/guardrails/sheeled", customProps: { icon: "/img/integrations/sheeled.png" } },
           "proxy/guardrails/reco",
```

### 3. Add the logo

Put a logo at `static/img/integrations/sheeled.png` in the docs repo. **This does
not exist yet** — there is no logo asset anywhere in the Sheeled repo. It needs
to be produced before the PR is opened, or the sidebar entry must drop its
`customProps` icon until one exists.

## Why the doc says what it says

Three points are load-bearing, because a reviewer will otherwise assume the
integration is broken:

- **It states plainly that Sheeled is self-hosted**, with no hosted `api_base`.
  Every other listed guardrail points at a vendor SaaS endpoint. On-prem is the
  whole point of Sheeled under data-localisation rules, but it has to be said
  explicitly or it reads as an unfinished integration.
- **`extra_headers` is in every config snippet.** LiteLLM only forwards a
  caller's header by value when the name is allowlisted; otherwise it sends the
  literal `"[present]"`. Per-request jurisdiction is Sheeled's most distinctive
  feature and it silently degrades to the server default without this.
- **The `block_detail` caveat is documented rather than hidden.** LiteLLM
  flattens a block into a plain `invalid_request_error`, dropping the structured
  reason. Saying so and pointing at the native proxy is more credible than
  implying the feature works end to end through the gateway.

## Verified against the code

Every command and response in `sheeled.md` was run against a `cargo build
--release` of commit `fd7f179` before being written down:

| Claim | Verified |
| --- | --- |
| `POST /beta/litellm_basic_guardrail_api` returns the contract's actions | yes |
| A caller-supplied destination in the body's `request_headers` blocks | yes |
| A `"[present]"` placeholder is ignored rather than parsed | yes |
| Per-request `x-sheeled-origin` changes the origin in `block_detail.transfer` | yes |
| `--enforcement redact` returns `GUARDRAIL_INTERVENED` with rewritten `texts` | yes |
| `--enforcement observe` returns `NONE` while still reporting `findings` | yes |
| Domestic (`NG` → `NG`) passes while `NG` → `KE` blocks | yes |

Regression tests for the first three were added to
`crates/sheeled-server/tests/http.rs`; the pre-existing tests only covered the
HTTP-header path, so the body path LiteLLM actually uses had no coverage.
