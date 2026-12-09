# African National Identifiers & Payment Formats — PII Detection Reference

Research compiled for building PII-detection guardrails (Presidio/TruLens-style) for AI gateways.
Covers 11 countries + African card schemes. Checksums noted where a documented algorithm exists.

**Reliability legend:** ✅ Verified (multiple/authoritative sources agree) · ⚠️ Best-effort (format is
documented but structure/checksum is partly unconfirmed) · ❌ Unconfirmed (flagged inline).

**Primary sources used:**
- Google libphonenumber `PhoneNumberMetadata.xml` (canonical E.164): https://raw.githubusercontent.com/google/libphonenumber/master/resources/PhoneNumberMetadata.xml
- Global IDs (per-country format specs): https://globalids.dev/index.json · https://globalids.dev/countries/
- Wikipedia "National identification number": https://en.wikipedia.org/wiki/National_identification_number
- Lookuptax tax-ID checkers: https://www.lookuptax.com/validate/
- Central Bank of Nigeria NUBAN circulars: https://www.cbn.gov.ng/out/2011/circulars/bspd/nuban%20proposals%20v%200%204-%2003%2009%202010.pdf
- Wikipedia "Payment card number" (BIN/IIN table): https://en.wikipedia.org/wiki/Payment_card_number

> **Important validation-design caveat (read first).** Several of these IDs have **no published
> checksum** and/or **overlap heavily with other identifiers**. In particular, **Nigeria's NIN, BVN,
> and TIN (JTB 10-digit), South Africa's SARS TIN, and Kenya's national ID are all bare digit strings**
> that collide with countless other numbers. Do **not** treat "N digits" alone as a PII signal — you
> will get false positives on phone numbers, amounts, dates, and serials. Anchor with context
> (field label, nearby keywords) or with a checksum where one exists (SA ID, NUBAN, Ghana TIN, KRA PIN).

---

## 1. Nigeria

### NIN — National Identification Number ✅ (format) / ❌ (no checksum)
- **Issuer:** National Identity Management Commission (NIMC).
- **Format:** exactly **11 digits**, all numeric. Example `13478900989`.
- **Structure:** *deliberately non-descriptive* — encodes no DOB, no region, no sex. It is effectively a
  random 11-digit number.
- **Checksum:** **None published.**
- **Practical regex:** `^[1-9]\d{10}$` (Global IDs uses a non-zero leading digit; treat `^\d{11}$` as the
  loose form and `^[1-9]\d{10}$` as the tightened form).
- **Collision warning:** 11 digits overlaps Nigerian phone numbers without the leading 0 (which are 10
  digits), amounts, and many serials. Context is essential.
- **Source:** https://globalids.dev/ng/nin/ · https://en.wikipedia.org/wiki/National_identification_number#Nigeria

### BVN — Bank Verification Number ✅ (format) / ❌ (no public checksum)
- **Issuer:** Central Bank of Nigeria (CBN) / NIBSS, biometric-linked to all of a person's bank accounts.
- **Format:** **11 digits**, unique per individual and identical across all banks.
- **Checksum:** **None published.** (Same 11-digit shape as NIN — the two are distinct numbers but
  indistinguishable by format alone.)
- **Regex:** `^\d{11}$`.
- **Source:** https://en.wikipedia.org/wiki/Bank_Verification_Number · Pryme BVN reference: https://www.mypryme.com/blog/bvn-facts-figures-rules-nigeria

### TIN / Tax ID — three coexisting formats ⚠️
Nigeria is mid-migration. Three shapes exist in the wild:
1. **Legacy NRS (ex-FIRS) TIN:** `8 digits + hyphen + 4 digits`, e.g. `01056346-0001` (the last 4 are a tax-office code, `-0001` = head office). Regex (loose): `^\d{8}-?\d{4}$`.
2. **JTB TIN (unified, 10 digits):** e.g. `1001201381`. Regex: `^\d{10}$`.
3. **Tax ID (from 1 Jan 2026):** **13 digits**, issued by the Nigeria Revenue Service (NRS) + Joint
   Revenue Board (JRB), replacing prior TINs. Regex: `^\d{13}$`.
- **Checksum:** **None published for any of the three.**
- **Note:** FIRS was renamed NRS in 2025 under the Nigeria Revenue Service (Establishment) Act 2025, and
  the Joint Tax Board became the Joint Revenue Board. A CAC **RC/BN** number is *not* a TIN.
- **Source:** https://www.lookuptax.com/validate/nigeria/tin

### Phone numbers (+234) ✅
- **Country code:** +234. **Trunk prefix:** 0. **NSN length:** 10 digits (national).
- **Mobile:** 10 digits nationally, written `0` + 10 digits = 11 digits locally, e.g. `8021234567`
  (national significant) / `08021234567` (with trunk 0) / `+234 802 123 4567`.
  - Mobile prefixes start with **070, 080, 081, 090, 091** (10-digit NSN). Example `8021234567`.
  - Regex (E.164): `^\+234[789]\d{9}$`; national w/ trunk: `^0[789][01]\d{8}$`.
- **Landline:** `20` + area code digit(s), e.g. `2033123456` (Lagos `0201…`).
- **Mobile number portability (2013)** means prefixes no longer reliably identify the carrier.
- **Source:** libphonenumber + https://en.wikipedia.org/wiki/Telephone_numbers_in_Nigeria

### Bank account number — NUBAN ✅ (has a check digit)
- **Official name:** Nigeria Uniform Bank Account Number. Introduced by CBN circular 30 Aug 2010;
  check-digit rule published 27 Apr 2011.
- **Format:** **10 digits** = 9-digit account serial (bank-chosen) + **1 check digit**.
- **Checksum algorithm (published):**
  1. Concatenate the **3-digit CBN bank code** + the **9-digit serial** → 12 digits.
  2. Multiply each digit by the repeating weights `3,7,3,3,7,3,3,7,3,3,7,3`.
  3. Sum products. Take `sum mod 10`. Check digit `= (10 − (sum mod 10)) mod 10`
     (a result of 10 becomes 0).
  4. Append to the 9-digit serial → the 10-digit NUBAN.
- **Worked example:** bank code `058`, serial `012345678` → weighted sum 215 → remainder 5 →
  check digit 5 → NUBAN `0123456785`.
- **Caveat (important):** the bank code is *not* inside the account number, so a NUBAN can pass the
  check under whichever bank code happens to fit. Because the check digit is a function of the bank
  code, retrying a bank-code list lets an arbitrary 10-digit string validate with probability
  `1 − 0.9ⁿ` — about **60%** for the ten codes Sheeled ships, and 10% even for a single code
  (the same rate as Luhn with no BIN prefix). The checksum therefore does **not** prove a NUBAN;
  Sheeled requires a context anchor ("account", "NUBAN") and treats a valid check as supporting
  evidence. Passing the check does not prove the account exists or who owns it.
- **Microfinance banks / PSBs / MMOs** use longer institution codes (5–6 digits) in the same weighting
  scheme; use the current NIBSS spec for those.
- **Sources:** CBN NUBAN circular 2011 (link above); https://www.mypryme.com/blog/nuban-check-digit-algorithm-nigeria

---

## 2. Kenya

### National ID (Maisha Namba / UPI) ⚠️
- **Issuer:** National Registration Bureau (NRB); the "Maisha Namba" / Unique Personal Identifier (UPI)
  is Kenya's newer foundational number, using the national ID number as the UPI for persons 18+.
- **Format:** **7 or 8 digits** (older cards 7, newer 8; some very old cards 6). Sequential, no structure.
- **Checksum:** **None.**
- **Regex:** `^\d{7,8}$`.
- **Collisions:** 7–8 digits is extremely generic (counts, amounts, years). Require context.
- **Sources:** https://globalids.dev/ke/id/ · https://www.readiwork.co.ke/blog/kenyan-id-number-check-verify-online · ID4Africa Kenya deck: https://id4africa.com/2024/ps1/PS1-2-Kenya-Final.pdf

### Huduma Namba ⚠️ (programme status uncertain)
- **What it is:** a single personal identifier assigned at birth/registration in the NIIMS programme,
  intended to consolidate citizen services and double as an East African travel document.
- **Format:** **not officially published.** Widely it is described as a **random alphanumeric** string.
  Headline claims of a fixed "Huduma Namba format" are **not authoritatively confirmed** — *treat this
  as ❌ unconfirmed and do not build a strict validator on it.* Maisha Namba (above) is the successor
  direction and reuses the ID number.
- **Source:** https://en.wikipedia.org/wiki/Huduma_Kenya (Huduma Namba section)

### KRA PIN (tax ID) ✅ (format) / ⚠️ (checksum — "letter", algorithm not public)
- **Issuer:** Kenya Revenue Authority.
- **Format:** **11 characters**: 1 leading letter + 9 digits + 1 trailing letter. Example `P000591096X`.
  - Leading letter: **A** = individual, **P** = entity/company (other letters exist for special cases).
- **Checksum:** the trailing letter is described by some sources as a checksum, **but KRA has not
  published the algorithm** — treat as format-only.
- **Regex:** `^[AP][0-9]{9}[A-Z]$` (broaden to `^[A-Z][0-9]{9}[A-Z]$` if unsure of first-letter set).
- **Sources:** https://www.lookuptax.com/validate/kenya/pin · https://taxid.pro/docs/countries/kenya

### Phone numbers (+254) ✅
- **Country code:** +254. **Trunk prefix:** 0. **NSN length:** 9 digits.
- **Mobile:** 9-digit NSN starting with 7 (or 1, e.g. `1xx` new ranges). Example `712123456` →
  local `0712123456`, international `+254712123456`.
- **Regex (E.164):** `^\+254(7\d{8}|1\d{8})$`; national: `^0(7\d{8}|1\d{8})$`.
- **Landline:** e.g. `202012345` (Nairobi `020…`).
- **Source:** libphonenumber + https://en.wikipedia.org/wiki/Telephone_numbers_in_Kenya

### M-Pesa (mobile money) — identifiers ✅ (format) / ⚠️ (no fixed number format)
- **"M-Pesa number" is not a distinct ID** — it is the customer's mobile number (above), stored as
  `254XXXXXXXXX`.
- **Paybill number:** a short business collection number (typically **5–6 digits**, e.g. `247247`).
- **Till number (Lipa na M-Pesa / Buy Goods):** a short merchant number (typically **5–6 digits**).
- **Pochi la Biashara:** personal-seller wallet tied to the phone number.
- **Regex guidance:** treat 5–6 digit integers with keywords "paybill"/"till"/"lipa na mpesa" as the PII
  signal; bare 5–6 digits alone are too generic to flag.
- **Sources:** https://www.safaricom.co.ke/media-center-landing/frequently-asked-questions/m-pesa-paybill · https://mobilemoney.co.ke/guides/mpesa-paybill/

---

## 3. South Africa

### ID number — 13 digits, Luhn check ✅ (confirming your prior knowledge — with one nuance)
- **Issuer:** Department of Home Affairs. Format `YYMMDD SSSS C A Z` (13 digits, numeric only).
- **Segments:**
  - `YYMMDD` — date of birth.
  - `SSSS` — gender/sequence: **0000–4999 female, 5000–9999 male** (reset daily).
  - `C` — citizenship: **0 = SA citizen, 1 = permanent resident**; also reported **2 = refugee**.
  - `A` — historically a **race classifier** (apartheid era); now expected to be **8 or 9**.
  - `Z` — **Luhn check digit.**
- **⚠️ Nuance / inconsistency to flag:** sources disagree slightly on `A`. English Wikipedia says "8 or 9";
  Global IDs says "fixed at 8 on modern numbers"; the older "National identification number" article
  describes the adjacent field differently. **Safe validator rule: don't hard-require `A ∈ {8,9}` — accept
  any digit there and rely on the Luhn check + a valid YYMMDD.** (`A ∈ {8,9}` is a reasonable *soft* signal.)
- **Checksum — Luhn** over the first 12 digits (the 13th is the check digit). Equivalent formulation:
  - X1 = sum of digits in odd positions (1,3,5,7,9,11) excluding Z;
  - X2 = 2 × (concatenation of digits in even positions); X3 = digit-sum of X2;
  - X4 = X1 + X3; Z = (10 − (X4 mod 10)) mod 10.
- **Regex:** `^\d{13}$`; validate DOB and Luhn for real detection.
- **Not unique** (2-digit year causes duplicates) — hence HANIS/ Smart ID.
- **Example:** `9807055009087` = citizen, born 5 Jul 1998, 10th male that day.
- **Sources:** https://en.wikipedia.org/wiki/South_African_identity_card · https://globalids.dev/za/id/ · https://en.wikipedia.org/wiki/National_identification_number#South_Africa

### Passport ❌ (format not confirmed here)
- SA passports are machine-readable (ICAO 9303). The **passport number format is not a fixed published
  pattern**; do not build a strict validator. (Commonly seen starting with a letter + digits, but this
  is *unconfirmed* — flag as such.)

### Tax number — SARS Income Tax Reference Number ✅ (format) / ❌ (no public check digit)
- **Official name:** Income Tax Reference Number (SARS reports it as the TIN for CRS/exchange).
- **Format:** **10 digits**; first digit is typically **0, 1, 2, 3, or 9** for income-tax numbers.
- **Checksum:** **None published.**
- **Regex:** `^\d{10}$` (tighten with `^[0-39]\d{9}$` as a soft rule — leading 0–3 or 9).
- **Related (different numbers, same 10-digit shape):** VAT registration starts with **4**; PAYE
  reference starts with **7**. Don't conflate them.
- **Sources:** https://www.lookuptax.com/docs/tax-identification-number/south-africa-tax-id-guide · https://taxid.pro/docs/countries/south-africa

### Phone numbers (+27) ✅
- **Country code:** +27. **Trunk prefix:** 0. **NSN length:** 9 digits.
- **Mobile:** 9-digit NSN starting with **6, 7, or 8**. Example `711234567` → `0711234567` →
  `+27711234567`.
- **Regex (E.164):** `^\+27[6-8]\d{8}$`; national: `^0[6-8]\d{8}$`.
- **Landline:** 9 digits starting `1x`, `2x`, `3x`, `4x`, `5x` (e.g. `101234567`; Cape Town `021…`).
- **Source:** libphonenumber + https://en.wikipedia.org/wiki/Telephone_numbers_in_South_Africa

---

## 4. Ghana

### Ghana Card / Ghana National ID — PIN ✅ (format) / ❌ (check digit not published)
- **Issuer:** National Identification Authority (NIA).
- **Format (current):** `GHA-XXXXXXXXX-C` = `GHA` prefix + **9-digit serial** + **1 check character**,
  i.e. **GHA + 10 digits**. Example `GHA-123456789-1`.
  - Some secondary sources (and the OECD's Ghana TIN specification) describe the serial as **8 or 9
    digits**; the NIA's own example uses 9. **Sheeled's detector accepts both** (see the regex below)
    and documents the disagreement rather than picking one.
  - Non-citizen cards use a **different 3-letter country code** in place of `GHA`; Sheeled does not
    match these (they are not Ghanaian citizens' data).
- **Checksum:** a trailing check character exists but **its algorithm is not officially published**.
  (Lookuptax notes that observed live TINs pass a weighted mod-11 with 10 → `X`, but this is not
  confirmed as the official rule.)
- **Regex (as shipped):** `\bGHA-?\d{8,9}-?[0-9X]\b` — the `GHA` prefix, an 8- or 9-digit serial,
  optional hyphens, and one check character (digit or `X`). Canonical strict form: `^GHA\d{10}$`.
- **Sources:** https://globalids.dev/gh/ghana-card/ · https://nia.gov.gh/ ·
  https://www.oecd.org/content/dam/oecd/en/topics/policy-issue-focus/aeoi/ghana-tin.pdf ·
  https://www.lookuptax.com/validate/ghana/tin

### TIN (GRA Taxpayer Identification Number) ⚠️ (format documented; check char algorithm not published)
- **Issuer:** Ghana Revenue Authority (GRA).
- **Format:** **11 characters** = 3-character prefix + 7 digits + 1 check char (0–9 or X). Example
  `C0001234560`.
  - Prefixes: **C00** = company; **P00** = individual (legacy — since 2021 individuals use the Ghana
    Card PIN); **G00** = government; **Q00** = foreign mission; **V00** = trust/co-op/other.
- **Key rule:** **Since 1 April 2021 the Ghana Card PIN is the individual's TIN** in Ghana. So a Ghana
  Card PIN like `GHA-123456789-1` *is* the tax ID for individuals.
- **Checksum:** check character present, **algorithm not published** by GRA.
- **Regex:** `^[A-Z]\d{10}$` for the 11-char organisation TIN (loosely).
- **Sources:** https://www.lookuptax.com/validate/ghana/tin · https://gra.gov.gh/tin/

### Phone numbers (+233) ✅
- **Country code:** +233. **Trunk prefix:** 0. **NSN length:** 9 digits.
- **Mobile:** 9-digit NSN starting with **2** or **5** (e.g. `231234567` → `0231234567` →
  `+233231234567`). Common prefixes: 024/054 (MTN), 020/050 (Vodafone/Telecel), 027/057 (AirtelTigo).
- **Regex (E.164):** `^\+233[25]\d{8}$`; national: `^0[25]\d{8}$`.
- **Landline:** 9 digits starting `3` (Accra `030…`).
- **Source:** libphonenumber + https://en.wikipedia.org/wiki/Telephone_numbers_in_Ghana

---

## 5. Egypt

### National ID (الرقم القومي) — 14 digits ⚠️ (structure documented; check digit "optional")
- **Issuer:** Civil Registry Authority (Ministry of Interior), Law No. 143 of 1994.
- **Format:** **14 digits**, numeric: `C YYMMDD GG SSSS D`
  - `C` (1) — century: **2 = 1900–1999, 3 = 2000–2099**.
  - `YYMMDD` (6) — date of birth.
  - `GG` (2) — **governorate of birth** code (e.g. 01 Cairo, 02 Alexandria, 21 Giza, 88 born abroad).
  - `SSSS` (4) — serial; last of these digits encodes **sex (odd = male, even = female)**.
  - `D` (1) — check digit. **The algorithm is NOT officially published** (Wikipedia calls it "optional").
- **Regex:** `^[23]\d{13}$`; validate with century+date+governorate for real detection.
- **Example:** `2 820427 03 3784 6`.
- **Sources:** https://en.wikipedia.org/wiki/Egyptian_National_Identity_Card · https://globalids.dev/eg/national-id/

### Phone numbers (+20) ✅
- **Country code:** +20. **Trunk prefix:** 0. **NSN length:** 10 digits (mobile).
- **Mobile:** 10-digit NSN starting **1** (e.g. `1001234567` → `01001234567` →
  `+201001234567`). Prefixes 010/011/012/015 (and 1[0-25]).
- **Regex (E.164):** `^\+201[0-25]\d{8}$`; national: `^01[0-25]\d{8}$`.
- **Landline:** 8–9 digits (`2…` Cairo, `3…` Alexandria).
- **Source:** libphonenumber + https://en.wikipedia.org/wiki/Telephone_numbers_in_Egypt

---

## 6. Morocco

### CIN — Carte d'Identité Nationale ✅ (format) / ❌ (no public checksum)
- **Issuer:** DGSN (Sûreté Nationale). Two numbering concepts exist — see note.
- **Card number / CIN (as printed):** **1–2 letters + up to 6 digits** (6–8 chars total), e.g. `S291363`,
  `Q059926`. The **letters identify the issuing office/city** (large prefix table exists, e.g. `A/AA` →
  Rabat, `B/BA/BB` → Casablanca, `C` → Fez, `K` → Tangier, `BX/DF/PK/PP/PS` → Moroccans abroad, etc.).
  - Regex: `^[A-Z]{1,2}\d{5,6}$`.
- **National Identity Number (internal, from World Bank ID4D diagnostic):** a separate structured number:
  `1–3 alpha region code` + `6 numeric serial` + `2 Luhn control digits` (12 chars total). **This is a
  different identifier from the printed CIN** — see the region-code table on the Morocco Wikipedia page.
  - ⚠️ Flag: the "Luhn control number" claim rests on the World Bank ID4D doc as relayed by Wikipedia;
  treat as **best-effort**, not confirmed by DGSN.
- **Sources:** https://globalids.dev/ma/cin/ · https://en.wikipedia.org/wiki/National_identity_card_(Morocco)

### Phone numbers (+212) ✅
- **Country code:** +212. **Trunk prefix:** 0. **NSN length:** 9 digits.
- **Mobile:** 9-digit NSN starting **6 or 7** (e.g. `650123456` → `0650123456` →
  `+212650123456`); also 5 in some ranges per libphonenumber fixed-line.
- **Regex (E.164):** `^\+212[5-8]\d{8}$`; **mobile-specific:** `^\+212[67]\d{8}$`; national:
  `^0[67]\d{8}$`.
- **Landline:** 9 digits starting **5** (e.g. `520123456`).
- **Source:** libphonenumber + https://en.wikipedia.org/wiki/Telephone_numbers_in_Morocco

---

## 7. Rwanda

### National ID / NPR number — 16 digits ⚠️ (structure per NIDA reporting; no checksum)
- **Issuer:** National Identification Agency (NIDA); the NPR (National Population Register) number is
  assigned first, then the ID card is issued at age 16.
- **Format:** **16 digits**, numeric. Common regex: `^[1-3](19|20)\d{2}[78]\d{10}$`.
- **Documented structure** (from Rwandan press reporting on the NIDA system; **not an official NIDA
  publication** — flag as best-effort):
  - **Digit 1** — holder status: **1 = citizen, 2 = refugee, 3 = foreigner**.
  - **Digits 2–5** — **year of birth** (`19xx`/`20xx`).
  - **Digit 6** — **gender: 7 = female, 8 = male**.
  - **Digits 7–13** — birth-order/serial.
  - **Digit 14** — number of times the ID has been issued (reissue counter).
  - (Digits 15–16 — remaining; exact meaning not confirmed.)
- **Checksum:** **None published.**
- **⚠️ Note:** the "gender = 7/8" convention (7 female, 8 male) is easy to get backwards — verify against
  live data before relying on it. Also note Rwanda has had documented cases of **duplicate/ multiple ID
  numbers** (Auditor General, 2025), so uniqueness assumptions are unsafe.
- **Sources:** https://www.ktpress.rw/2025/06/why-are-rwandans-getting-multiple-national-id-numbers-auditor-general-points-to-a-system-flaw/ · https://gist.github.com/africlouds/472445e1f9645d7666d173cca4db4720 · https://www.nida.gov.rw/

### Phone numbers (+250) ✅
- **Country code:** +250. **Trunk prefix:** 0. **NSN length:** 9 digits.
- **Mobile:** 9-digit NSN starting **7** (e.g. `720123456` → `0720123456` → `+250720123456`);
  `7[2378-9]` per libphonenumber (MTN 78/79, Airtel 72/73).
- **Regex (E.164):** `^\+2507[2389]\d{7}$`; national: `^07[2389]\d{7}$`.
- **Landline:** 9 digits starting `2` (Kigali `025…`).
- **Source:** libphonenumber + https://en.wikipedia.org/wiki/Telephone_numbers_in_Rwanda

---

## 8. Senegal

### CNI / NIN — Numéro d'Identification National ⚠️ (17-digit form; CEDEAO card)
- **Issuer:** under **décret n° 2016-1536** (CEDEAO/ECOWAS biometric identity card).
- **Format (current NIN):** **17 digits** — `S RR YYYYMMDD NNNNN C`:
  - Digit 1 — **sex: 1 = male, 2 = female**.
  - Digits 2–3 — **region code** of registration.
  - Digits 4–11 — **full date of birth YYYYMMDD**.
  - Digits 12–16 — 5 computer-generated serial digits.
  - Digit 17 — check digit. **Algorithm not published.**
- **Regex:** `^[12]\d{16}$`.
- **⚠️ Version note:** **older digitised CNI cards used a 13-character format** — support both if you
  expect legacy data. Convert/validate 17-digit as primary.
- **Checksum:** **None published.**
- **Sources:** https://globalids.dev/sn/nin/ · https://www.divancitoyen.com/numero-de-carte-didentite-nationale/ (cited by Global IDs)

### Phone numbers (+221) ✅
- **Country code:** +221. **Trunk prefix:** 0. **NSN length:** 9 digits.
- **Mobile:** 9-digit NSN starting **7** (e.g. `701234567` → `0701234567` → `+221701234567`);
  prefix `7[0-9]`.
- **Regex (E.164):** `^\+2217[015-9]\d{7}$`; national: `^07[015-9]\d{7}$`.
- **Landline:** 9 digits starting **3** (`33…` Dakar).
- **Source:** libphonenumber + https://en.wikipedia.org/wiki/Telephone_numbers_in_Senegal

---

## 9. Ethiopia

### Fayda ID / FIN — Fayda Identification Number ⚠️ (format verified; no checksum)
- **Issuer:** National ID Program (NIDP); Digital Identification Proclamation No. 1284/2023.
- **Official name of the number:** **FIN (Fayda Identification Number)**, aka "Fayda number".
- **Format:** **12 digits**, assigned randomly.
- **Structure:** *deliberately non-descriptive* — encodes no DOB, location, or sex.
- **Checksum:** **None published.**
- **Regex:** `^[1-9]\d{11}$` (Global IDs); loose `^\d{12}$`.
- **Collision warning:** 12 bare digits are extremely generic — require context.
- **Sources:** https://globalids.dev/et/fin/ · https://id.gov.et/ · https://en.wikipedia.org/wiki/Fayda_ID

### Phone numbers (+251) ✅
- **Country code:** +251. **Trunk prefix:** 0. **NSN length:** 9 digits.
- **Mobile:** 9-digit NSN starting **9** (and 7) — e.g. `911234567` → `0911234567` →
  `+251911234567`; prefixes `9[1-9]`, `7[0-9]`.
- **Regex (E.164):** `^\+251(9\d|7\d)\d{7}$`; national: `^0(9\d|7\d)\d{7}$`.
- **Landline:** 9 digits starting `11` (Addis) or `2`–`5`.
- **Source:** libphonenumber + https://en.wikipedia.org/wiki/Telephone_numbers_in_Ethiopia

---

## 10. Tanzania

### NIDA number (NIN) — 20 digits ⚠️ (format per NIDA/WIPO presentation; no checksum)
- **Issuer:** National Identification Authority (NIDA).
- **Format:** **20 digits**, formatted `YYYYMMDD-XXXXX-XXXXX-XX` (hyphens are display-only; store as
  20 digits).
  - `YYYYMMDD` (8) — **full date of birth**.
  - `XXXXX` (5) — **registration locality code**.
  - `XXXXX` (5) — **serial number**.
  - `XX` (2) — trailing administrative digits.
- **Checksum:** **None published.** (Structure is from a government presentation cited by WIPO;
  treat segment meanings as best-effort.)
- **Regex:** `^(19|20)\d{18}$` (Global IDs) or loose `^\d{20}$`, plus a valid YYYYMMDD prefix.
- **Note:** 20 digits is long and distinctive — a decent PII signal once anchored to 20 digits + a
  valid date prefix.
- **Sources:** https://globalids.dev/tz/nin/ · https://nida.go.tz/ · https://ocrstudio.ai/blog/tanzania-id-verification-how-to-authenticate-nida-id-cards-driver-licenses-and-passports/ (cites WIPO presentation)

### Phone numbers (+255) ✅
- **Country code:** +255. **Trunk prefix:** 0. **NSN length:** 9 digits.
- **Mobile:** 9-digit NSN starting **6 or 7** (e.g. `621234567` → `0621234567` →
  `+255621234567`); prefixes `6[0-35-9]`, `7\d`.
- **Regex (E.164):** `^\+255(6\d|7\d)\d{7}$`; national: `^0(6\d|7\d)\d{7}$`.
- **Landline:** 9 digits starting `2` (Dar `022…`).
- **Source:** libphonenumber + https://en.wikipedia.org/wiki/Telephone_numbers_in_Tanzania

---

## 11. Uganda

### NIN — National Identification Number ✅ (format) / ❌ (no public checksum)
- **Issuer:** National Identification & Registration Authority (NIRA).
- **Format:** **14 alphanumeric characters**, beginning with a **2-letter class+sex prefix**:
  - `CM` = male citizen, `CF` = female citizen. (Other first letters cover residents/refugees.)
- **Structure (documented *convention*, best-effort):** chars 1–2 = class+sex (`CM`/`CF`); chars 3–4 =
  **last two digits of year of birth**; remainder = NIRA-assigned serial. (The year-of-birth claim is
  from a third-party decoder, **not** an official NIRA spec — verify before relying.)
- **Checksum:** **None published.**
- **Regex:** `^C[MF][0-9A-Z]{12}$` (Global IDs canonical); broader `^[A-Z]{2}[0-9A-Z]{12}$`.
- **Sources:** https://globalids.dev/ug/nin/ · https://www.nira.go.ug/ · https://validatelist.com/validate/national-id/uganda/

### Phone numbers (+256) ✅
- **Country code:** +256. **Trunk prefix:** 0. **NSN length:** 9 digits.
- **Mobile:** 9-digit NSN starting **7** (e.g. `712345678` → `0712345678` →
  `+256712345678`); prefixes `7[0-9]` (MTN 77/78/76/39, Airtel 70/75/74).
- **Regex (E.164):** `^\+2567\d{8}$`; national: `^07\d{8}$`.
- **Landline:** 9 digits starting `3`/`4` (Kampala `041…`/`031…`).
- **Source:** libphonenumber + https://en.wikipedia.org/wiki/Telephone_numbers_in_Uganda

---

## Cross-country quick-reference table

| Country | Primary ID | Length | Chars | Checksum | Regex |
|---|---|---|---|---|---|
| Nigeria | NIN | 11 | digits | none | `^[1-9]\d{10}$` |
| Nigeria | BVN | 11 | digits | none | `^\d{11}$` |
| Nigeria | NUBAN account | 10 | digits | ⚠️ CBN weighted mod-10, but the bank code is unknown — **supporting evidence only** (≈60% false-pass over a bank-code list) | `^\d{10}$` |
| Nigeria | TIN | 12 / 10 / 13 | digits | none | `^\d{8}-?\d{4}$` / `^\d{10}$` / `^\d{13}$` |
| Kenya | National ID | 7–8 | digits | none | `^\d{7,8}$` |
| Kenya | KRA PIN | 11 | alnum | trailing letter (algo unpublished) | `^[AP]\d{9}[A-Z]$` |
| South Africa | ID number | 13 | digits | **YES** — Luhn | `^\d{13}$` |
| South Africa | Income Tax Ref | 10 | digits | none | `^[0-39]\d{9}$` |
| Ghana | Ghana Card PIN | 13 | alnum | check char (unpublished) | `^GHA\d{10}$` |
| Ghana | GRA TIN | 11 | alnum | check char (unpublished) | `^[A-Z]\d{10}$` |
| Egypt | National ID | 14 | digits | check digit (unpublished) | `^[23]\d{13}$` |
| Morocco | CIN | 6–8 | alnum | none (printed form) | `^[A-Z]{1,2}\d{5,6}$` |
| Rwanda | National ID | 16 | digits | none | `^[1-3](19|20)\d{2}[78]\d{10}$` |
| Senegal | NIN (CNI) | 17 | digits | check digit (unpublished) | `^[12]\d{16}$` |
| Ethiopia | Fayda FIN | 12 | digits | none | `^[1-9]\d{11}$` |
| Tanzania | NIDA NIN | 20 | digits | none | `^(19|20)\d{18}$` |
| Uganda | NIN | 14 | alnum | none | `^C[MF][0-9A-Z]{12}$` |

## Phone quick-reference (E.164 mobile)

| Country | Code | Mobile E.164 regex | Notes |
|---|---|---|---|
| Nigeria | +234 | `^\+234[789]\d{9}$` | 10-digit NSN; 070/080/081/090/091 |
| Kenya | +254 | `^\+254(7\d{8}|1\d{8})$` | 9-digit NSN |
| South Africa | +27 | `^\+27[6-8]\d{8}$` | 9-digit NSN |
| Ghana | +233 | `^\+233[25]\d{8}$` | 9-digit NSN |
| Egypt | +20 | `^\+201[0-25]\d{8}$` | 10-digit NSN |
| Morocco | +212 | `^\+212[67]\d{8}$` | 9-digit NSN |
| Rwanda | +250 | `^\+2507[2389]\d{7}$` | 9-digit NSN |
| Senegal | +221 | `^\+2217[015-9]\d{7}$` | 9-digit NSN |
| Ethiopia | +251 | `^\+251[97]\d{8}$` | 9-digit NSN |
| Tanzania | +255 | `^\+255[67]\d{8}$` | 9-digit NSN |
| Uganda | +256 | `^\+2567\d{8}$` | 9-digit NSN |

(All from Google libphonenumber `PhoneNumberMetadata.xml`; mobile patterns simplified to the common case.)

---

## African payment cards

### How card numbers work (universal)
- Governed by **ISO/IEC 7812**. PAN is **8–19 digits** (Visa/Mastercard/Discover commonly accept up to
  19). Structure: **IIN/BIN** (leading **6** digits; extended to **8–10** in ISO 7812 fifth edition,
  2017) + variable account identifier + **1 Luhn check digit**.
- **Validation:** Luhn over the whole PAN; then range-check the leading digits (BIN).
- **MII** (first digit) hints at the scheme family: 4 = Visa, 5 = Mastercard, 34/37 = Amex, 6 = Discover/
  UnionPay/Elo, 1 = UATP, 2 = Mastercard 2-series.

### International schemes in Africa (Visa / Mastercard / etc.)
- **Visa** — IIN `4`, lengths 13/16/19. Regex: `^4\d{12}(\d{3}){0,2}$`.
- **Mastercard** — IIN `51–55` and `2221–2720` (2-series live since 2016), 16 digits.
  Regex: `^(5[1-5]\d{4}|222[1-9]\d{3}|22[3-9]\d{4}|2[3-6]\d{5}|27[01]\d{4}|2720\d{3})\d{10}$`.
- **American Express** — `34`, `37`, 15 digits. Regex: `^3[47]\d{13}$`.
- **UnionPay** — `62`, 16–19 digits (widely used in Africa for China-linked trade).
- **Discover / Diners** — `6011`, `64[4-9]`, `65`, plus `622126–622925`; Diners `30`,`36`,`38`,`39`.
- **Maestro** (Mastercard debit) — `5018`,`5020`,`5038`,`5893`,`6304`,`6759`,`6761–6763`, 12–19 digits.

### Africa/regional-specific card schemes

| Scheme | Country/owner | Notes | IIN/BIN |
|---|---|---|---|
| **Verve** | Nigeria — **Interswitch** (private) | Africa's first domestic EMV scheme (2009); tens of millions of cards; expanded to East Africa (KCB, 2015). Accepted overseas via Discover alliance. | **`506099–506198`, `650002–650027`, `507865–507964`**; length **16/18/19**. (BIN databases list ~216 Verve ranges.) |
| **AfriGo** | Nigeria — **CBN + NIBSS** (sovereign, launched Jan 2023) | Nigeria's national domestic scheme (RuPay/Troy analogue); local processing & data sovereignty. | ⚠️ Public BIN range **not authoritatively published** — flag as unconfirmed; treat AfriGo as a Nigerian-issued card distinguished by issuer, not yet by a citable prefix. |
| **PayAttitude** | Nigeria (licensed scheme) | Token/phone-number-based payments (no plastic required). | ❌ No published global BIN range found. |
| **Meeza** | Egypt — under Central Bank of Egypt | Egypt's national payment scheme (debit/prepaid/wallets); ~4 BIN ranges recorded. | **`507803`** confirmed (Egyptian Banks Company). Other 4 ranges not enumerated here. |
| **3Line Card Management** | Nigeria (licensed) | Card management/processing rather than an issuing brand. | n/a |
| **mCash / others** | Nigeria | Legacy mobile-token schemes. | n/a |

- **Nigeria's CBN-licensed card/payment schemes (2026):** Verve, AfriGo, Mastercard, Visa, UnionPay,
  American Express, PayAttitude, 3Line. Verve and AfriGo are the two indigenous schemes.
- **Other African national schemes to be aware of** (not in your list but common in the region):
  - **GIM-UEMOA** (UEMOA/WAEMU West African monetary union) — domestic interbank card scheme.
  - **GAB / GIMAC** (Central Africa) — regional interbank card schemes.
  - **Meeza** (Egypt, above). Consider these when widening coverage.
- **Sources:** https://en.wikipedia.org/wiki/Payment_card_number · https://en.wikipedia.org/wiki/Verve_International ·
  https://cbiconsort.com/blog/2026-list-of-card-payment-schemes-licensed-to-operate-in-nigeria ·
  https://bincheck.io/details/506100 · https://binlist.io/507803/ · https://nibss-plc.com.ng/what-is-afrigo-the-domestic-card-scheme-for-a-cashless-nigeria/

### Practical BIN detection strategy for Africa
1. Run **Luhn** on any 13–19 digit candidate; drop failures.
2. Match against the **global** prefixes above (Visa/MC/Amex/UnionPay/Discover).
3. Match **Verve** against `506099–506198`, `650002–650027`, `507865–507964` — high-value for
   Nigeria-heavy traffic. ⚠️ `5060xx` is shared with some other issuers in BIN databases, so pair with
   other signals (issuer country from a look-up, or Nigerian context).
4. Treat **AfriGo / PayAttitude / Meeza** as context-flagged (country + scheme keyword) rather than
   prefix-flagged until ranges are published.
5. Never rely on the BIN alone to decide "this is a card" in a text stream — cards, account numbers, and
   IDs collide; require a **10+ digit run that passes Luhn *and* a plausible BIN prefix**.

---

## Recommended detector-hardening notes (from findings)

1. **Only a few of these carry a check digit strong enough to stand alone:** South Africa ID
   (**Luhn** over the whole number plus an embedded validated date), and all **payment cards**
   (Luhn **and** a BIN prefix). Nigeria's NUBAN has a published check digit but the bank code it is
   computed over is *not* in the account number, so it is only supporting evidence — about 60% of
   arbitrary 10-digit strings pass some bank code in a list (10% even for a single code). Ghana TIN is
   *unpublished*. Everything else is format-only.
2. **Bare numeric lengths are weak signals.** 7–8 digits (Kenya ID), 10 digits (SA TIN, NUBAN, Nigerian
   phone w/o prefix), 11 digits (NIN, BVN, KRA-PIN digits), 12 digits (Fayda), 13 digits (SA ID,
   Ghana Card) all collide with ordinary numbers. **Require a keyword/field-label anchor** (e.g. "NIN",
   "BVN", "KRA PIN", "Ghana Card", "Fayda", "NIDA", "NUBAN", "Tax ID") within a token window.
3. **Document the version skew:** Nigeria has 3 TIN formats mid-migration; Senegal has 13- vs 17-char
   CNI; Morocco has printed CIN vs internal NIN; Kenya is moving ID → Maisha Namba.
4. **Two-version soft validators** (accept either legacy or current) are safer than strict ones for
   Ghana Card (8–10 digit tail) and Senegal (13/17).
5. **Don't hard-code the SA `A` digit** to {8,9}; use Luhn + valid DOB, treat {8,9} as a scoring bonus.
6. **Flag anything you cannot confirm** in production logs rather than silently dropping it — this
   reference explicitly marks several items ❌/⚠️ so your validator can fail open with logging.

## Items explicitly NOT confirmed here (do not over-trust)

- Huduma Namba exact format (no official spec) — Maisha Namba reuses the ID number.
- Ghana Card / Ghana TIN **check-character algorithm** (existence yes, algorithm no).
- Egypt national ID **check-digit algorithm** (existence stated, algorithm not published).
- Senegal NIN and Morocco internal NIN **check algorithms** (unpublished / best-effort).
- Rwanda ID digit meanings 15–16, and the gender 7/8 convention sanity.
- Uganda NIN year-of-birth segment (third-party decoder claim).
- **AfriGo BIN range** and PayAttitude BIN range (not published/confirmed).
- South Africa passport number pattern (no fixed published pattern).
