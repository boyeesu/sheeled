"""End-to-end tests for the Sheeled Guardrails AI validators.

These run against a live ``sheeled-server``. Set ``SHEELED_URL`` to point at
one, or the tests start their own on the default port. Run with:

    python3 -m pytest integrations/guardrails-ai/tests -v

The tests skip cleanly if ``httpx`` is not installed.
"""

import os
import sys

import pytest

sys.path.insert(
    0, os.path.join(os.path.dirname(__file__), "..")
)

httpx = pytest.importorskip("httpx")

from sheeled_guardrails import SheeledAfricanPII, SheeledTransfer  # noqa: E402


BASE_URL = os.environ.get("SHEELED_URL", "http://localhost:8081")


def _server_up() -> bool:
    try:
        return httpx.get(f"{BASE_URL}/healthz", timeout=2).status_code == 200
    except httpx.HTTPError:
        return False


pytestmark = pytest.mark.skipif(
    not _server_up(),
    reason=f"no Sheeled server at {BASE_URL}",
)


def test_clean_text_passes():
    v = SheeledAfricanPII(base_url=BASE_URL, destination="NG")
    assert v.check("Please review the quarterly report.").passed


def test_nigerian_pii_fails():
    v = SheeledAfricanPII(base_url=BASE_URL, destination="NG")
    outcome = v.check("Customer NIN 13478900989 on file.")
    assert not outcome.passed
    assert outcome.findings
    assert any(f["entity"] == "NG_NIN" for f in outcome.findings)


def test_bare_digit_string_is_suppressed():
    # An 11-digit reference with no NIN/BVN keyword must not trip the validator.
    v = SheeledAfricanPII(base_url=BASE_URL, destination="NG")
    assert v.check("Order reference 13478900989 shipped.").passed


def test_cross_border_transfer_blocks():
    v = SheeledTransfer(destination="KE", base_url=BASE_URL)
    assert not v.check("Customer NIN 13478900989").passed


def test_domestic_transfer_passes():
    v = SheeledTransfer(destination="NG", base_url=BASE_URL)
    # Domestic processing is permitted; findings may still be reported.
    assert v.check("Customer NIN 13478900989").passed


def test_unreachable_server_raises():
    v = SheeledAfricanPII(base_url="http://127.0.0.1:1", timeout=1)
    from sheeled_guardrails import SheeledError

    with pytest.raises(SheeledError):
        v.check("anything")


# --- Guardrails AI integration -------------------------------------------
#
# These exercise the real `Guard().use(...)` path. They need guardrails-ai
# installed; the rest of the file works without it.
#
# The dependency is resolved here, but the skip is applied per-test rather than
# with a module-level `importorskip`: a module-level skip would discard the six
# tests above too, and the runner then collects nothing and exits non-zero
# (`pytest` treats "no tests collected" as failure), which is how a missing
# optional dependency turned into a red CI run.
guardrails = None
try:
    import guardrails  # noqa: F401
except ImportError:
    pass

needs_guardrails = pytest.mark.skipif(
    guardrails is None,
    reason="guardrails-ai is not installed",
)


@needs_guardrails
def test_guard_accepts_the_validator():
    from guardrails import Guard

    guard = Guard().use(
        SheeledAfricanPII(base_url=BASE_URL, destination="NG", on_fail="noop")
    )
    assert not guard.validate("Customer NIN 13478900989").validation_passed
    assert guard.validate("Please review the quarterly report.").validation_passed


@needs_guardrails
def test_guard_transfer_blocks_cross_border_only():
    from guardrails import Guard

    cross = Guard().use(
        SheeledTransfer(destination="KE", base_url=BASE_URL, on_fail="noop")
    )
    assert not cross.validate("Customer NIN 13478900989").validation_passed

    domestic = Guard().use(
        SheeledTransfer(destination="NG", base_url=BASE_URL, on_fail="noop")
    )
    assert domestic.validate("Customer NIN 13478900989").validation_passed
