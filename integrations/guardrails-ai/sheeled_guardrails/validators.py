"""Guardrails AI validators backed by a Sheeled server.

When ``guardrails-ai`` is installed, the validators subclass its ``Validator``
base class and are registered so ``Guard().use(...)`` accepts them. When it is
not installed, they still work through :meth:`check`, which returns a neutral
:class:`ValidationOutcome` and needs only ``httpx``.
"""

from __future__ import annotations

from dataclasses import dataclass
from typing import Any, Callable, Optional

import httpx

# The validators are Guardrails AI validators when the framework is present and
# plain objects otherwise. Binding the base class here keeps the two classes
# expressed once instead of twice.
try:  # pragma: no cover - depends on the environment
    from guardrails.validator_base import Validator as _Validator
    from guardrails.validator_base import register_validator as _register_validator

    _HAS_GUARDRAILS = True
except ImportError:  # pragma: no cover
    _HAS_GUARDRAILS = False

    class _Validator:  # type: ignore[no-redef]
        """Stand-in base class used when guardrails-ai is not installed."""

        rail_alias = ""

        def __init__(self, on_fail: Optional[Callable[..., Any]] = None, **_: Any):
            self.on_fail = on_fail

        def validate(self, value: Any, metadata: Optional[dict[str, Any]] = None):
            return self._validate(value, metadata or {})

    def _register_validator(
        name: str, data_type: str, has_guardrails_endpoint: bool = False
    ) -> Callable[[Any], Any]:
        def decorator(cls: Any) -> Any:
            cls.rail_alias = name
            return cls

        return decorator


class SheeledError(RuntimeError):
    """Raised when the Sheeled server cannot be reached or returns an error."""


@dataclass
class ValidationOutcome:
    """A framework-independent validation result.

    Guardrails AI's ``PassResult``/``FailResult`` require the ``guardrails-ai``
    package, which is an optional dependency. The client exposes this neutral
    type from :meth:`check` so it can be used and tested without it; the
    ``__call__`` entry points adapt it to Guardrails when installed.
    """

    passed: bool
    message: str = ""
    findings: Optional[list[dict[str, Any]]] = None


def _call_guardrail(
    base_url: str,
    texts: list[str],
    input_type: str,
    destination: Optional[str],
    timeout: float,
) -> dict[str, Any]:
    """Call the LiteLLM-compatible guardrail endpoint on a Sheeled server."""
    headers = {"content-type": "application/json"}
    if destination:
        headers["x-sheeled-destination"] = destination
    payload = {"input_type": input_type, "texts": texts, "request_data": {}}
    url = base_url.rstrip("/") + "/beta/litellm_basic_guardrail_api"
    try:
        resp = httpx.post(url, json=payload, headers=headers, timeout=timeout)
        resp.raise_for_status()
    except httpx.HTTPError as exc:  # pragma: no cover - network path
        raise SheeledError(f"Sheeled request failed: {exc}") from exc
    return resp.json()


@_register_validator(name="sheeled/african-pii", data_type="string")
class SheeledAfricanPII(_Validator):
    """Detect African PII via Sheeled.

    Returns ``PassResult`` when no findings are present under the configured
    policy and ``FailResult`` otherwise. Findings are included in the failure
    message so a caller can see which entity fired.
    """

    name = "SheeledAfricanPII"

    def __init__(
        self,
        base_url: str = "http://localhost:8081",
        destination: Optional[str] = None,
        timeout: float = 10.0,
        on_fail: Optional[Callable[..., Any]] = None,
    ) -> None:
        super().__init__(on_fail=on_fail)
        self.base_url = base_url
        self.destination = destination
        self.timeout = timeout

    def check(self, value: str) -> ValidationOutcome:
        """Validate without requiring guardrails-ai. Returns a neutral outcome."""
        body = _call_guardrail(
            self.base_url, [value], "request", self.destination, self.timeout
        )
        findings = body.get("findings", [])
        if body.get("action") == "BLOCKED" or findings:
            entities = ", ".join(f.get("entity", "?") for f in findings)
            return ValidationOutcome(
                passed=False,
                message=(
                    body.get("blocked_reason")
                    or f"Sheeled found African PII: {entities}"
                ),
                findings=findings,
            )
        return ValidationOutcome(passed=True, findings=findings)

    def _validate(self, value: str, _metadata: dict[str, Any]):  # pragma: no cover
        FailResult, PassResult = _results()
        outcome = self.check(value)
        if outcome.passed:
            return PassResult()
        return FailResult(error_message=outcome.message, fix_value=None)


@_register_validator(name="sheeled/transfer", data_type="string")
class SheeledTransfer(_Validator):
    """Evaluate a cross-border transfer decision via Sheeled policy.

    The origin jurisdiction is server-side configuration (``sheeled-server
    --origin``); only the destination is selectable per request.
    """

    name = "SheeledTransfer"

    def __init__(
        self,
        destination: str,
        base_url: str = "http://localhost:8081",
        timeout: float = 10.0,
        on_fail: Optional[Callable[..., Any]] = None,
    ) -> None:
        super().__init__(on_fail=on_fail)
        self.destination = destination
        self.base_url = base_url
        self.timeout = timeout

    def check(self, value: str) -> ValidationOutcome:
        """Validate without requiring guardrails-ai. Returns a neutral outcome."""
        body = _call_guardrail(
            self.base_url, [value], "request", self.destination, self.timeout
        )
        if body.get("action") == "BLOCKED":
            return ValidationOutcome(
                passed=False,
                message=body.get(
                    "blocked_reason", "transfer blocked by Sheeled policy"
                ),
                findings=body.get("findings", []),
            )
        return ValidationOutcome(passed=True, findings=body.get("findings", []))

    def _validate(self, value: str, _metadata: dict[str, Any]):  # pragma: no cover
        FailResult, PassResult = _results()
        outcome = self.check(value)
        if outcome.passed:
            return PassResult()
        return FailResult(error_message=outcome.message, fix_value=None)


def _results():  # pragma: no cover - only reached when guardrails-ai is present
    """Return ``(FailResult, PassResult)`` from guardrails-ai."""
    from guardrails.validators import FailResult, PassResult

    return FailResult, PassResult
