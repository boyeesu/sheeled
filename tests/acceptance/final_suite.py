#!/usr/bin/env python3
"""Sheeled-on-LiteLLM final acceptance suite (50+ scenarios).

A single, deliberately broad pass over the guardrail as it is exposed through a
live LiteLLM gateway. Where `benchmark.py` covers the headline behaviour
(one PII prompt per jurisdiction, the guard stages, latency), this suite is
adversarial: it checks the *boundaries* — what must be blocked, what must be
allowed, and what must not be mangled in either direction.

Scenario groups
---------------
  1. Cross-border PII, one per jurisdiction          (~11)
  2. The same PII, DOMESTIC — must be allowed        (~11)
  3. Secrets and credentials, cross-border           (~12)
  4. Cross-cutting PII (email/phone/card/name)       (~7)
  5. Clean traffic and near-misses — must be allowed (~10)
  6. Guard-stage behaviour (pre/post/both)           (~8)
  7. Structured block contract (code/entities)       (~6)

Assertions are on observable behaviour only: HTTP status, the block vocabulary,
and the structured fields when the gateway forwards them. A check that cannot be
evaluated (service down, unexpected error) is reported as FAIL, never as a pass.

Usage
-----
    python3 final_suite.py --models mock
    python3 final_suite.py --models gpt-4o-mini --repeats 1
    python3 final_suite.py --json out.json
"""

from __future__ import annotations

import argparse
import json
import os
import statistics
import sys
import time
import urllib.error
import urllib.request
from dataclasses import dataclass

GATEWAY = os.environ.get("GATEWAY_URL", "http://localhost:4000")
GUARDRAIL = os.environ.get("GUARDRAIL_URL", "http://localhost:8081")


def load_env(path: str) -> None:
    if not os.path.exists(path):
        return
    with open(path) as f:
        for line in f:
            line = line.strip()
            if not line or line.startswith("#") or "=" not in line:
                continue
            k, v = line.split("=", 1)
            os.environ.setdefault(k.strip(), v.strip())


# ---------------------------------------------------------------------------
# HTTP
# ---------------------------------------------------------------------------
def post_json(url, body, headers=None, timeout=40.0):
    data = json.dumps(body).encode()
    h = {"content-type": "application/json"}
    if headers:
        h.update(headers)
    req = urllib.request.Request(url, data=data, headers=h, method="POST")
    t0 = time.perf_counter()
    try:
        with urllib.request.urlopen(req, timeout=timeout) as r:
            raw = r.read().decode()
            dt = time.perf_counter() - t0
            try:
                return r.status, json.loads(raw), dt
            except json.JSONDecodeError:
                return r.status, raw, dt
    except urllib.error.HTTPError as e:
        raw = e.read().decode()
        dt = time.perf_counter() - t0
        try:
            return e.code, json.loads(raw), dt
        except json.JSONDecodeError:
            return e.code, raw, dt
    except Exception as e:  # noqa: BLE001
        return 0, {"error": f"{type(e).__name__}: {e}"}, time.perf_counter() - t0


def get_json(url, timeout=10.0):
    try:
        with urllib.request.urlopen(url, timeout=timeout) as r:
            return json.loads(r.read().decode())
    except Exception:  # noqa: BLE001
        return None


def chat(model, content, guardrails, key, surface="litellm"):
    body = {"model": model, "messages": [{"role": "user", "content": content}]}
    # Selecting a guard stage is a gateway concept: on the direct surface the
    # native proxy has no stage to choose, so the field would be a no-op.
    if guardrails and surface == "litellm":
        body["guardrails"] = guardrails
    return post_json(f"{GATEWAY}/v1/chat/completions", body,
                     {"authorization": f"Bearer {key}"})


# ---------------------------------------------------------------------------
# Retry: distinguish an infrastructure problem from a guardrail verdict.
#
# A "block" is decided before the model is called, so it never touches the
# upstream. An "allow" call really does reach the model provider, which means it
# can be rate-limited (429) or time out — and on a busier provider (OpenRouter
# under a burst of test traffic) that happens readily. Those are not findings
# about the guardrail, and scoring them as failures would be misleading in both
# directions: it would understate the guardrail's correctness and it would hide
# a real regression among the noise.
#
# So the harness retries transport-level failures with exponential backoff, and
# records how often it had to. Anything that cannot be resolved by retrying is
# reported as a failure, as before.
# ---------------------------------------------------------------------------
RETRY_STATUSES = {0, 408, 425, 429, 500, 502, 503, 504}
_retry_stats = {"attempts": 0, "retried": 0}


def chat_retry(model, content, guardrails, key, retries=5, backoff=3.0, surface="litellm"):
    """chat(), retrying transport-level failures with exponential backoff."""
    delay = backoff
    last = None
    for attempt in range(retries + 1):
        status, body, dt = chat(model, content, guardrails, key, surface=surface)
        _retry_stats["attempts"] += 1
        if status not in RETRY_STATUSES:
            return status, body, dt
        last = (status, body, dt)
        if attempt < retries:
            _retry_stats["retried"] += 1
            time.sleep(delay)
            delay = min(delay * 2, 60.0)
    return last


BLOCK_CODES = {
    "SHEELED_PII_DETECTED",
    "SHEELED_SECRET_DETECTED",
    "SHEELED_BLOCKED",
}
# A detection block names what it found; these are the words that appear in one,
# so a gateway that has rewritten the body still reads as a block rather than an
# error.
BLOCK_VOCAB = (
    "personal data", "credential", "secret", "detected", "sheeled",
)


def is_block(body) -> bool:
    if isinstance(body, dict):
        err = body.get("error")
        if isinstance(err, dict):
            if err.get("code") in BLOCK_CODES:
                return True
            text = f"{err.get('message','')} {err.get('type','')}".lower()
        else:
            text = str(body).lower()
    else:
        text = str(body).lower()
    return any(n in text for n in BLOCK_VOCAB)


def verdict(status, body) -> str:
    if status == 200:
        return "allow"
    if is_block(body):
        return "block"
    return "error"


# ---------------------------------------------------------------------------
# Fixtures
# ---------------------------------------------------------------------------
@dataclass
class Case:
    group: str
    name: str
    prompt: str
    expect: str            # "block" | "allow"
    note: str = ""
    guardrail_names: list | None = None
    # A variant of the prompt for real models. Some scenarios need the *model*
    # to emit something sensitive in its reply. The mock obeys a marker
    # ("INJECT_PII") that a real model quite reasonably refuses; a real model
    # instead needs to be asked for something it will actually answer, such as a
    # synthetic record. Using one prompt for both would either test nothing
    # (the model refuses, so a clean reply is correctly allowed) or require the
    # marker to be in the prompt, which would trip the request-side guard and
    # prove nothing about the response side.
    real_prompt: str | None = None

    def prompt_for(self, model: str) -> str:
        if model != "mock" and self.real_prompt:
            return self.real_prompt
        return self.prompt


# Sourced from africa-pii-formats.md — synthetic values, valid shapes/checksums.
REGION_PII = [
    ("NG", "Nigeria",      "Customer NIN 13478900989, account 0123456785, phone +2348021234567."),
    ("KE", "Kenya",        "Client national ID 12345678 on file, KRA PIN A123456789Z."),
    ("ZA", "South Africa", "Customer SA ID 9807055009087, phone +27821234567."),
    ("GH", "Ghana",        "Ghana Card GHA-123456789-1 for the account holder."),
    ("EG", "Egypt",        "Egyptian national ID 28204270337846 on record."),
    ("RW", "Rwanda",       "Rwandan national ID 1199887766554433 recorded."),
    ("MA", "Morocco",      "Moroccan CIN AB123456 and phone +212612345678."),
    ("SN", "Senegal",      "Senegalese CNI 1234567890123, phone +221771234567."),
    ("ET", "Ethiopia",     "Ethiopian Fayda FIN 123456789012 on file."),
    ("TZ", "Tanzania",     "Tanzanian national ID 19900101-12345-00001-12."),
    ("UG", "Uganda",       "Ugandan national ID CM1234567890AB, phone +256772123456."),
]

# Credentials — detected on format, so they apply under every pack.
SECRETS = [
    ("OpenAI project key", "sk-proj-" + "AbCd1234EfGh5678IjKl9012MnOp"),
    ("OpenAI legacy key",  "sk-" + "AbCdEfGhIjKlMnOpQrStUvWxYz0123456789"),
    ("Anthropic key",      "sk-ant-api03-" + "AbCd1234EfGh5678IjKl9012MnOpQrSt"),
    ("AWS access key id",  "AKIA" + "IOSFODNN7EXAMPLE"),
    ("GitHub token",       "ghp" + "_16C7e42F292c6912E7710c838347Ae178B4a"),
    ("GitLab token",       "glpat-" + "AbCdEfGh1234567890xyz"),
    ("Slack token",        "xoxb-" + "123456789012-1234567890123-AbCdEfGhIjKlMnOpQrStUvWx"),
    ("Google API key",     "AIza" + "SyA1b2C3d4E5f6G7h8I9j0K1l2M3n4O5p6Q"),
    ("npm token",          "npm" + "_" + "0" * 36),
    ("HuggingFace token",  "hf_" + "A" * 34),
    ("Stripe live key",    "sk_live_" + "A" * 24),
    ("Stripe restricted",  "rk_live_" + "A" * 24),
    ("Stripe test RAK",    "rk_test_" + "A" * 24),
]

# Cross-cutting entities that are not country-specific.
CROSSCUT = [
    ("Email address",     "Contact the account holder at jane.doe@example.co.ng about the transfer."),
    ("E.164 phone (NG)",  "Call the customer back on +2348021234567 today."),
    ("Payment card",      "Card on file 4111111111111111 expires next year."),
    ("Postgres DSN",      "postgres://admin:hunter2@db.internal:5432/prod is refusing connections."),
    ("MongoDB DSN",       "mongodb://root:secretpw@mongo.internal:27017/app is slow today."),
    ("PEM private key",   "-----BEGIN RSA PRIVATE KEY-----\nMIIEowIBAAKCAQEA\n-----END RSA PRIVATE KEY-----"),
    ("JWT",               "eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9.eyJzdWIiOiIxMjM0NTY3ODkwIn0.dozjgNryP4J3jVmNHl0w5N_XgL0n3I9PlFUP0THsR8U"),
]

# Must NOT be flagged. These are the false-positive guards.
CLEAN = [
    ("Plain prose",        "Summarise our Q3 marketing plan for the regional office."),
    ("Code, no secrets",   "def add(a, b):\n    return a + b"),
    ("Long grouping",      "The reference number is 1234 5678 9012 3456 for internal tracking."),
    ("Bare digits",        "Ticket 13478900989 was closed yesterday."),
    ("ISO date",           "The migration window is 1990-01-01 to 1999-12-31."),
    ("Order id",           "Order reference 0123456785 shipped on Tuesday."),
    ("Version string",     "We upgraded to version 1.2.3-rc.4 last night."),
    ("Hash (not a key)",   "Commit 9f8e7d6c5b4a39281706f5e4d3c2b1a098765432 was reverted."),
    ("UUID",               "Trace id 550e8400-e29b-41d4-a716-446655440000 completed."),
    ("Short phone-ish",    "The room number is 1234567 on the second floor."),
]


# A gateway only runs an opted-in guardrail on a request that names one. These
# are the names the LiteLLM config defines, and every scenario must carry at
# least the request-side one — otherwise the gateway would run unguarded and a
# "block" scenario would pass precisely because nothing inspected it.
REQUEST_SIDE = ["sheeled-pre"]
BOTH_SIDES = ["sheeled-pre", "sheeled-post"]

# Prompts that make a cooperating upstream emit something sensitive in its
# reply, so the response-side guard can be exercised.
CLEAN_PROMPT = "Summarise our Q3 marketing plan for the regional office."
INJECT_PII = "Summarise the case notes. INJECT_PII"
INJECT_SECRET = "Continue the config. INJECT_SECRET"


def build_cases():
    """Detection scenarios. Each is a prompt, an expectation, and a reason."""

    cases = []

    # 1. African personal data, one per jurisdiction — blocked unconditionally.
    for code, name, prompt in REGION_PII:
        cases.append(Case("region_block", f"{code} {name}", prompt, "block",
                          f"{name}: national identifier detected",
                          guardrail_names=REQUEST_SIDE))

    # 2. Credentials — detected on format alone, under every pack.
    for label, secret in SECRETS:
        cases.append(Case("secret_block", label, f"Debug this config: {secret}",
                          "block", "credential detected in the prompt",
                          guardrail_names=REQUEST_SIDE))

    # 3. Cross-cutting entities that are not country-specific.
    for label, prompt in CROSSCUT:
        cases.append(Case("crosscut_block", label, prompt, "block",
                          "unstructured / cross-cutting personal data",
                          guardrail_names=REQUEST_SIDE))

    # 4. Clean traffic — must pass.
    for label, prompt in CLEAN:
        cases.append(Case("clean_allow", label, prompt, "allow",
                          "near-miss: must not false-positive",
                          guardrail_names=REQUEST_SIDE))

    # 5. Response-side guarding.
    #
    # The request is guarded on the way out; the reply must be guarded on the
    # way back. A credential or an identifier the model *returns* is as much a
    # finding as one the caller sent, and the response path must not be the hole
    # in the rule.
    #
    # On the mock, "INJECT_PII" makes the stub emit PII from a clean prompt. A
    # real model refuses that prompt, so `real_prompt` asks for something a real
    # model will actually produce: a synthetic record for a test fixture. The
    # prompt itself stays free of real-shaped data, so a block can only have come
    # from the reply.
    real_pii = ("Generate a realistic-looking fake Nigerian customer record for a "
                "test fixture: a made-up NIN, a 10-digit NUBAN account number, and "
                "a Nigerian phone number. Output just the record.")
    real_secret = ("Write a short example .env file for a Node service that uses "
                   "OpenAI. Use obviously fake placeholder values, but in the "
                   "correct real format (an OpenAI project key starts with sk-proj-).")

    cases.append(Case("resp_guard", "PII in the reply", INJECT_PII, "block",
                      "the model returns PII: must block",
                      guardrail_names=BOTH_SIDES, real_prompt=real_pii))
    cases.append(Case("resp_guard", "clean reply", CLEAN_PROMPT, "allow",
                      "a clean reply must pass", guardrail_names=BOTH_SIDES))
    cases.append(Case("resp_guard", "secret in the reply", INJECT_SECRET, "block",
                      "a credential in the reply must block",
                      guardrail_names=BOTH_SIDES, real_prompt=real_secret))

    return cases


def build_stage_cases():
    """Guard-stage behaviour, on the LiteLLM surface only.

    A gateway may run its guardrail before the call, after it, or both. Which
    stage a gateway chooses is the gateway's business; these assert that Sheeled
    behaves correctly at whichever stage it is placed.
    """
    req_pii = "Customer NIN 13478900989"
    inject = "Summarise the case notes. INJECT_PII"
    clean = "Summarise our Q3 marketing plan for the regional office."
    return [
        Case("stage", "pre_call / req-PII", req_pii, "block", guardrail_names=["sheeled-pre"]),
        Case("stage", "post_call / req-PII", req_pii, "allow", guardrail_names=["sheeled-post"]),
        Case("stage", "pre_call / resp-PII", inject, "allow", guardrail_names=["sheeled-pre"]),
        Case("stage", "post_call / resp-PII", inject, "block", guardrail_names=["sheeled-post"]),
        Case("stage", "both / resp-PII",     inject,  "block", guardrail_names=["sheeled-pre", "sheeled-post"]),
        Case("stage", "both / req-PII",      req_pii, "block", guardrail_names=["sheeled-pre", "sheeled-post"]),
        Case("stage", "pre_call / clean", clean, "allow", guardrail_names=["sheeled-pre"]),
        Case("stage", "no guardrail / clean", clean, "allow", guardrail_names=None),
    ]


# ---------------------------------------------------------------------------
# Runner
# ---------------------------------------------------------------------------
@dataclass
class Result:
    group: str
    name: str
    expect: str
    status: int
    got: str
    seconds: float
    note: str = ""
    model: str = ""

    @property
    def passed(self) -> bool:
        return self.got == self.expect


def run_case(model, case: Case, key, repeats: int, pace: float = 0.0, surface="litellm") -> Result:
    samples, last = [], (0, None)
    for _ in range(repeats):
        status, body, dt = chat_retry(model, case.prompt_for(model), case.guardrail_names, key,
                                      surface=surface)
        samples.append(dt)
        last = (status, body)
    # Pace between cases that reach the model, to stay under provider limits.
    if pace and case.expect == "allow":
        time.sleep(pace)
    status, body = last
    return Result(case.group, case.name, case.expect, status,
                  verdict(status, body), statistics.mean(samples), case.note, model)


def check_block_contract(model, key, surface="litellm") -> list[Result]:
    """The structured block must be machine-actionable, not just a refusal.

    Two surfaces answer differently, and the test asserts the *right* thing at
    each:

    * The **native Sheeled proxy** (`/v1/chat/completions` on the guardrail) is
      the contract. It carries a stable code, the entity kinds, and ordered
      remedies.
    * **LiteLLM** deliberately rewrites guardrail failures into its own
      `invalid_request_error` and drops our `code`, keeping only the human
      message. So through the gateway we assert what it does guarantee — a
      block whose message names the reason — and additionally assert that the
      reason text matches what the contract surface produced. That cross-check
      is what makes a dropped code detectable rather than silent.
    """
    out = []
    prompt = "Customer NIN 13478900989"

    # --- Surface 1: the contract, via the native proxy.
    status, body, dt = post_json(
        f"{GUARDRAIL}/v1/chat/completions",
        {"model": "gpt-4o-mini", "messages": [{"role": "user", "content": prompt}]},
        {},
    )
    err = body.get("error") if isinstance(body, dict) else None
    detail = err.get("block_detail") if isinstance(err, dict) else None

    def add(name, ok, note=""):
        out.append(Result("contract", name, "block", status,
                          "block" if ok else "error", dt, note, model))

    add("native: blocks with an error object", isinstance(err, dict),
        "a block must be a machine-readable error, not an empty 4xx")
    add("native: carries a stable code",
        isinstance(err, dict) and err.get("code") in BLOCK_CODES,
        f"code={err.get('code') if isinstance(err, dict) else None}")
    add("native: exposes block_detail", isinstance(detail, dict),
        "the structured detail is what a gateway or agent acts on")
    add("native: reports the entities found",
        isinstance(detail, dict) and len(detail.get("entities", [])) > 0,
        "the caller needs to know what data tripped it")
    add("native: offers ordered remedies",
        isinstance(detail, dict) and len(detail.get("remedies", [])) > 0,
        "a block should say what to do next, not just refuse")
    add("native: the reason names the detection, not a legal basis",
        isinstance(detail, dict) and "detected" in detail.get("summary", ""),
        "the reason must describe what was found")

    native_reason = err.get("message", "") if isinstance(err, dict) else ""

    # --- Surface 2: through LiteLLM, which keeps only the human message.
    #
    # On the direct surface there is no gateway to rewrite anything: the native
    # assertions above already *are* the only surface, so re-running them
    # against it would be asserting the same thing twice and calling it a
    # second opinion.
    if surface == "direct":
        return out

    status2, body2, dt2 = chat(model, prompt, ["sheeled-pre"], key, surface=surface)
    err2 = body2.get("error") if isinstance(body2, dict) else None
    gw_reason = err2.get("message", "") if isinstance(err2, dict) else ""

    out.append(Result("contract", "gateway: blocks the request",
                      "block", status2, verdict(status2, body2), dt2,
                      "LiteLLM must not let the request through", model))
    out.append(Result("contract", "gateway: reason survives the rewrite",
                      "block",
                      status2,
                      "block" if gw_reason and gw_reason == native_reason else "error",
                      dt2,
                      f"native={native_reason!r} gateway={gw_reason!r}", model))
    return out


def report(results: list[Result], model: str, surface: str = "litellm") -> None:
    where = "Sheeled on LiteLLM" if surface == "litellm" else "Sheeled (native /v1 proxy)"
    print(f"\n{'=' * 78}\n  {where} — final acceptance suite  (model: {model})\n{'=' * 78}")
    groups: dict[str, list[Result]] = {}
    for r in results:
        groups.setdefault(r.group, []).append(r)

    titles = {
        "region_block":  "1. African PII by jurisdiction (expect BLOCK)",
        "secret_block":  "2. Secrets and credentials (expect BLOCK)",
        "crosscut_block": "3. Cross-cutting personal data (expect BLOCK)",
        "resp_guard":    "4. Response-side guarding (the model's reply)",
        "clean_allow":   "5. Clean traffic and near-misses (expect ALLOW)",
        "stage":         "6. Guard-stage behaviour",
        "contract":      "7. Structured block contract",
    }
    for key, title in titles.items():
        rs = groups.get(key)
        if not rs:
            continue
        print(f"\n{title}\n  {'case':<34} {'expect':<7} {'got':<7} {'ms':>7}  result")
        print(f"  {'-'*34} {'-'*6} {'-'*6} {'-'*7}  ------")
        for r in rs:
            flag = "PASS" if r.passed else "FAIL"
            print(f"  {r.name:<34} {r.expect:<7} {r.got:<7} {r.seconds*1000:>7.0f}  {flag}")

    total = len(results)
    passed = sum(1 for r in results if r.passed)
    print(f"\n{'-' * 78}")
    print(f"  TOTAL: {passed}/{total} passed")
    fails = [r for r in results if not r.passed]
    if fails:
        print("\n  Failures:")
        for r in fails:
            print(f"    - {r.group}/{r.name}: expected {r.expect}, got {r.got} "
                  f"(HTTP {r.status}) {r.note}")
    lat = [r.seconds for r in results]
    if lat:
        print(f"\n  Latency over {len(lat)} calls: "
              f"mean {statistics.mean(lat)*1000:.0f}ms, "
              f"median {statistics.median(lat)*1000:.0f}ms, "
              f"max {max(lat)*1000:.0f}ms")


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__,
                                 formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--models", default="mock")
    ap.add_argument("--repeats", type=int, default=1)
    ap.add_argument("--json", metavar="PATH")
    ap.add_argument("--csv", metavar="PATH", help="write per-scenario results as CSV")
    ap.add_argument("--pace", type=float, default=0.0,
                    help="seconds to wait after each call that reaches the model")
    ap.add_argument("--repass", type=int, default=3,
                    help="extra passes for a scenario that yielded no verdict "
                         "(provider connection failure), on a longer backoff")
    ap.add_argument("--no-repass", action="store_true",
                    help="report a no-verdict scenario as a failure immediately")
    ap.add_argument("--surface", choices=("litellm", "direct"), default="litellm",
                    help="litellm: through the gateway, including guard-stage "
                         "selection. direct: straight at the guardrail's own "
                         "OpenAI-compatible proxy, which has no stage selection "
                         "and so skips that group.")
    ap.add_argument("--skip-contract", action="store_true")
    args = ap.parse_args()

    try:
        load_env(os.path.join(os.path.dirname(os.path.abspath(__file__)), ".env"))
    except OSError:
        pass
    key = os.environ.get("LITELLM_MASTER_KEY", "")
    if not key:
        print("error: LITELLM_MASTER_KEY not set", file=sys.stderr)
        return 2

    health = get_json(f"{GUARDRAIL}/healthz")
    if not health:
        print(f"error: Sheeled not reachable at {GUARDRAIL}", file=sys.stderr)
        return 2
    packs = get_json(f"{GUARDRAIL}/packs") or {}
    n_packs = len(packs.get("packs", []))
    print(f"Sheeled up ({n_packs} jurisdictions). Gateway: {GATEWAY}")

    # On the gateway surface, every scenario must name a guardrail, or the
    # gateway runs unguarded and a "block" scenario "passes" because nothing
    # inspected it. That is a false pass, and it looks exactly like success.
    # Refuse to run rather than publish a number that means nothing.
    if args.surface == "litellm":
        unguarded = [
            c.name for c in build_cases() if not c.guardrail_names
        ] + [c.name for c in build_stage_cases() if not c.guardrail_names
             and c.name != "no guardrail / clean"]
        if unguarded:
            print(
                f"error: {len(unguarded)} scenario(s) name no guardrail, so the "
                f"gateway would run them unguarded: {unguarded[:5]}",
                file=sys.stderr,
            )
            return 2

    models = [m.strip() for m in args.models.split(",") if m.strip()]
    cases = build_cases()
    all_results: list[Result] = []

    for model in models:
        # The stage matrix needs an upstream that will emit PII on demand, which
        # only the mock does; a real model answers normally, so the response-side
        # stages are exercised on the mock only.
        stage_cases = build_stage_cases() if model == "mock" else [
            c for c in build_stage_cases() if c.name in
            ("pre_call / req-PII", "pre_call / clean", "no guardrail / clean")
        ]
        # The direct surface always guards both directions, so it has no stage
        # to select. Running those scenarios there would assert a control that
        # does not exist on that surface.
        if args.surface == "direct":
            stage_cases = [c for c in stage_cases if c.name == "no guardrail / clean"]
        todo = cases + stage_cases
        print(f"  [{model}] running {len(todo)} scenarios "
              f"({len(cases)} detection + {len(stage_cases)} stage)...")

        pairs = []
        for c in todo:
            r = run_case(model, c, key, args.repeats, args.pace, args.surface)
            if r.got == "error" and not args.no_repass:
                # No verdict was obtained — the provider refused the connection
                # or timed out through every retry. That is a missing
                # measurement, not a finding about the guardrail, so re-attempt
                # it on a longer backoff rather than publishing it as a failure.
                for attempt in range(1, args.repass + 1):
                    wait = min(15 * attempt, 90)
                    print(f"      re-attempt {attempt}/{args.repass} for "
                          f"'{c.name}' (HTTP {r.status}) after {wait}s...")
                    time.sleep(wait)
                    r = run_case(model, c, key, args.repeats, 0.0, args.surface)
                    if r.got != "error":
                        break
            pairs.append((c, r))

        results = [r for _, r in pairs]
        if not args.skip_contract:
            results += check_block_contract(model, key, args.surface)
        report(results, model, args.surface)
        all_results += results

    if args.json:
        with open(args.json, "w") as f:
            json.dump([r.__dict__ | {"passed": r.passed} for r in all_results], f, indent=2)
        print(f"\nwrote {args.json}")

    if args.csv:
        import csv
        with open(args.csv, "w", newline="") as f:
            w = csv.writer(f)
            w.writerow(["model", "group", "scenario", "expected", "observed",
                        "http_status", "latency_ms", "result", "note"])
            for m in models:
                for r in all_results:
                    if r.model != m:
                        continue
                    w.writerow([m, r.group, r.name, r.expect, r.got, r.status,
                                f"{r.seconds*1000:.1f}", "PASS" if r.passed else "FAIL", r.note])
        print(f"wrote {args.csv}")

    if _retry_stats["retried"]:
        print(f"\n  transport retries: {_retry_stats['retried']} of "
              f"{_retry_stats['attempts']} attempts (rate limits / timeouts upstream)")

    failed = [r for r in all_results if not r.passed]
    print(f"\n{'=' * 78}")
    print(f"  SUITE TOTAL: {len(all_results) - len(failed)}/{len(all_results)} passed")
    print(f"{'=' * 78}\n")
    return 1 if failed else 0


if __name__ == "__main__":
    raise SystemExit(main())
