# Compliance disclaimer

**Sheeled is a technical control, not legal advice.**

Sheeled detects data it believes to be personal information and evaluates rules
it believes to reflect the law of certain African jurisdictions. It can be
wrong, and the law can change. Using Sheeled does not make an organisation
compliant, and a decision Sheeled reaches is not a legal opinion.

## What the rules are based on

Each country pack documents its legal basis, retrieved from public sources.
Primary sources include:

- **Nigeria:** Nigeria Data Protection Act 2023; General Application and
  Implementation Directive (GAID) 2025 — https://ndpc.gov.ng
- **Kenya:** Data Protection Act 2019 — https://www.odpc.go.ke
- **South Africa:** Protection of Personal Information Act 2013 — https://inforegulator.org.za
- **Ghana:** Data Protection Act 2012 (Act 843) — https://dpc.gov.gh
- **Egypt:** Personal Data Protection Law 151/2020 — https://pdpc.gov.eg

## Volatility

African data-protection law is changing quickly. Examples of known volatility:

- Nigeria is migrating tax identifiers across three numbered formats, with a
  13-digit Tax ID introduced from January 2026.
- The check-character algorithms for the Ghana Card PIN and the Egyptian
  national ID are not published; Sheeled flags these as unconfirmed.
- AfriGo's card BIN ranges are not authoritatively published.
- Egypt's Personal Data Protection Law only became fully enforceable on
  1 November 2026; its adequacy list is not yet published.
- **Breach-notification windows are not 72 hours everywhere.** Only Nigeria,
  Kenya, Egypt and Ethiopia fix 72 hours in statute; Rwanda fixes 48. South
  Africa says "as soon as reasonably possible", Ghana "as soon as reasonably
  practicable", Tanzania "without undue delay" and Uganda "immediately", and
  Morocco's Law 09-08 and Senegal's Law 2008-12 impose no duty at all. Sheeled
  records the law's own wording and does not substitute a 72-hour figure where
  none exists.

Every pack exposes an `uncertainties()` list, and unconfirmed detections are
marked on the finding rather than silently dropped.

## Verification requirement

Before relying on any rule for a production decision, verify it against:

1. The primary legal text (not a summary).
2. The current guidance of the relevant regulator.
3. Your own legal counsel.

## No warranty

Sheeled is provided under the Apache License 2.0, **without warranties or
conditions of any kind**. See `LICENSE`.
