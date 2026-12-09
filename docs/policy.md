# Policy

Sheeled's compliance and cross-border transfer rules are written in **Rego**,
the Open Policy Agent language, and evaluated by an embedded interpreter
(`regorus`). Nothing leaves the process; this works offline and air-gapped.

## Why Rego

- Compliance rules can be reviewed and changed by people who do not write Rust.
- Sheeled interoperates with existing OPA policy packs for African frameworks.
- The same decision logic runs inside the customer's own boundary.

## Bundle layout

```
policies/
  ng/
    transfer.rego   # package sheeled.ng       — outbound transfer decision
    aml.rego        # package sheeled.ng.aml   — thresholds
  ke/ ...
  za/ ...
  gh/ ...
  eg/ ...
```

Each bundle exposes a `decision` rule returning an object:

```json
{ "decision": "ALLOW" | "BLOCK" | "REDACT_THEN_ALLOW" | "FLAG",
  "reason": "...",
  "entities": ["NG_NIN", "..."] }
```

Sheeled feeds Rego an `input` document with the shape produced by
`PolicyInput::to_rego_input()`:

```json
{
  "jurisdiction": "NG",
  "destination": "KE",
  "legal_basis": "consent",
  "consent_documented": true,
  "entities_present": ["NG_NIN"],
  "contains_special_category": false,
  "redactable": ["NG_NIN", "NG_BVN", "NG_NUBAN", "PAYMENT_CARD"],
  "amount": null
}
```

## The transfer regimes this encodes

The bundles encode the *shape* of each jurisdiction's transfer regime, taken
from primary law:

| Country | Regime | Source |
|---|---|---|
| Nigeria | adequacy / safeguards / consent | NDPA 2023 s.43 |
| Kenya | Malabo ratifiers deemed adequate | DPA 2019 Part VI |
| South Africa | comparable protection or consent | POPIA s.72 |
| Ghana | safeguards or consent | DPA 2012 (Act 843) |
| Egypt | licence or permit required | PDPL Law 151/2020 |
| Rwanda | consent / Malabo ratifiers | Law 058/2021 |
| Morocco | CNDP authorisation or express consent | Law 09-08 art.43-44 |
| Senegal | sufficient protection / consent / authorisation | Law 2008-12 |
| Ethiopia | hard localisation; Authority approval only | Proclamation 1321/2024 Art. 22 |
| Tanzania | permit-only | PDPA 2022 s.27 |
| Uganda | adequate protection and consent | DPPA 2019 s.19 |

### How "adequacy" is modelled

Only Kenya's regime names a concrete class of adequate states: its regulations
deem AU **Malabo Convention** ratifiers to offer "appropriate safeguards".
Sheeled encodes that as the set `malabo_ratifiers := {"GH", "RW", "SN"}` — the
three Sheeled jurisdictions that have ratified Malabo.

Several other bundles (Ghana, Rwanda, Senegal, Uganda) have an adequacy limb but
no published adequacy list. For those, treating a fellow Malabo ratifier as
adequate is **Sheeled's modelling assumption**, drawn from the Convention's
mutual-recognition intent — not an express statutory list. A deployment that
disagrees can replace the one-line `malabo_ratifiers` set; the decision chain is
otherwise unchanged. Nigeria, unlike Kenya, does not deem Malabo ratifiers
adequate, so its bundle requires an established safeguards basis or consent.

## Breach-notification windows

The bundles also carry a `breach_notification` object so operators can plan an
incident process per jurisdiction. Critically, **most African regimes do not fix
a number of hours**, and Sheeled does not invent one:

| Country | Standard (the law's words) | Statutory hours |
|---|---|---|
| Nigeria | within 72 hours | 72 |
| Kenya | within 72 hours | 72 |
| South Africa | as soon as reasonably possible | none |
| Ghana | as soon as reasonably practicable (DPC guidance: 72h) | none |
| Egypt | within 72 hours | 72 |
| Rwanda | within 48 hours | 48 |
| Morocco | none — Law 09-08 imposes no duty | none |
| Senegal | none — Law 2008-12 imposes no duty | none |
| Ethiopia | within 72 hours | 72 |
| Tanzania | without undue delay (working target: 72h) | none |
| Uganda | immediately | none |

`breach_notification_hours` was replaced by
`CountryPack::breach_notification`, which returns a `BreachNotification` with
the standard in the law's own words, the `statutory_hours` only where the
statute fixes one, and a non-statutory `guidance_hours` where a regulator
publishes a working expectation.

## Ordering

Decisions use Rego's ordered `else` chain, so exactly one rule wins and the
outcome is deterministic. Precedence is written explicitly in each bundle —
for `sheeled.ng`, domestic processing is checked first, then special-category
redaction, then adequacy, then consent, then contract necessity.

## Not legal advice

These bundles are a technical control. They encode rules that change, and the
researched sources include secondary material. Always verify against primary
legal text and current regulator guidance before relying on a decision.
