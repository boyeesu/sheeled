# Sheeled validators for Guardrails AI

Thin Python wrappers that expose Sheeled to the Guardrails AI ecosystem, so a
`Guard().use(...)` pipeline can call Sheeled as a validator.

Two validators are provided:

- `SheeledAfricanPII` — detects African PII in text.
- `SheeledTransfer` — evaluates a cross-border transfer decision.

Both call a running `sheeled-server`; they do not reimplement detection, because
the detection logic lives in one place (the Rust engine) on purpose.

## Install

```sh
pip install sheeled-guardrails
```

## Use

```python
from guardrails import Guard
from sheeled_guardrails import SheeledAfricanPII

guard = Guard().use(
    SheeledAfricanPII(
        base_url="http://localhost:8081",
        # Optional: evaluate a cross-border transfer instead of a domestic scan.
        destination=None,
        on_fail="noop",
    )
)

result = guard.validate("Customer NIN 13478900989")
print(result.validation_passed)
```

Both validators are proper `Validator` subclasses registered with Guardrails
(`sheeled/african-pii`, `sheeled/transfer`), so `Guard().use(...)` works as
above. The full `Guard` path is covered by `tests/test_validators.py`.

## Using it without guardrails-ai

Guardrails AI is an optional dependency. If you only want the HTTP call, both
validators expose a framework-independent `check()` that returns a
`ValidationOutcome`:

```python
from sheeled_guardrails import SheeledAfricanPII

v = SheeledAfricanPII(base_url="http://localhost:8081", destination="NG")
outcome = v.check("Customer NIN 13478900989")
print(outcome.passed, outcome.findings)
```

## Testing

The tests run against a live `sheeled-server`. Point `SHEELED_URL` at one, or
start one on the default port; the tests skip cleanly if no server is reachable.

```sh
sheeled-server --bind 127.0.0.1:8081 --origin NG &
python3 -m pytest integrations/guardrails-ai/tests -v
```

Without `guardrails-ai` installed, the non-`Guard` tests still run (via
`check()`); the `Guard`-path tests skip automatically.

When `guardrails-ai` is absent, use `check()`. The `Guardrail`-style `__call__`
entry point is supplied by the framework, so it is only meaningful once
`guardrails-ai` is installed.

## Note on packaging

The Guardrails AI Hub requires validators to be MIT-licensed dependencies;
Sheeled is Apache-2.0, which is compatible. The Hub's submission path has had
outages (a WAF bug blocking larger validator files), so this package is also
published directly to PyPI, which is the more reliable channel.
