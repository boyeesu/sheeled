# Security Policy

## Reporting a vulnerability

Please report security issues **privately**, not in a public issue.

Use GitHub's [private vulnerability reporting](https://github.com/boyeesu/sheeled/security/advisories/new)
(Security → Report a vulnerability). If you cannot, email the maintainer listed
in the repository profile.

Include, as far as you can:

- what the issue is and which component (crate, endpoint, pack),
- a minimal reproduction — a request, an input string, or a test,
- the impact you believe it has,
- any suggested fix.

You will get an acknowledgement within **72 hours** and a decision on severity
and timeline within **7 days**. We will credit you in the advisory unless you
ask us not to.

## What counts as a vulnerability here

Sheeled is a privacy control, so its threat model is wider than "does it crash".
We treat all of the following as security issues:

- **Detection bypass** — crafted or ordinary input that carries African PII the
  engine should catch but does not, especially where the miss causes an unlawful
  transfer decision to return `ALLOW`.
- **False positive that blocks legitimate traffic** at scale, where an attacker
  can trigger it deliberately (a denial-of-service on the guardrail).
- **Policy-engine flaws** — a Rego rule that returns the wrong decision, an
  input that makes the decision depend on something it should not, or a way to
  make the engine fail **open** rather than closed.
- **Audit-log integrity** — anything that lets a decision be altered, reordered,
  deleted, or forged without breaking the hash chain or the Ed25519 signature,
  or that leaks raw personal data into the log (which stores only kinds and
  spans by design).
- **Memory-safety or panic** in the Rust core reachable from untrusted input.
- **Request smuggling / header confusion** in the OpenAI-proxy or HTTP surfaces,
  including the `x-sheeled-destination` header.
- **Secrets in logs or responses** — e.g. an upstream API key echoed to a client.

## Not in scope

- The accuracy of a statutory rule or the adequacy of a lexicon. If a rule is
  wrong *legally*, that is a documentation/coverage issue — open a normal issue
  with a citation.
- Known, documented limitations (for example, an identifier we cannot confirm
  and therefore flag as low-confidence).
- Findings that require a modified binary or a compromised host.
- Missing hardening with no demonstrated impact.

## Supported versions

Sheeled is pre-1.0. Security fixes land on `main` and in the next tagged
release; there are no maintained old branches yet. Pin a tag or image digest and
watch releases for advisories.

## Disclosure policy

We follow coordinated disclosure: a fix is prepared privately, released, and the
advisory published with credit. We ask that you give us reasonable time before
disclosing publicly, and we will agree a date with you.
