//! Detector wiring for the Nigeria pack.

use super::patterns::*;
use sheeled_core::Detector;
use sheeled_core::EntityKind;
use sheeled_detect::{ChecksumDetector, RegexDetector, RegexRule};

/// The CBN bank codes Sheeled attempts when validating a NUBAN.
///
/// The bank code is not embedded in the account number, so validation has to
/// try known codes. This is an **allowlist of the codes in active use**, not a
/// proof of validity: with this many codes an arbitrary 10-digit string passes
/// the check with probability `≈1 - 0.9^n`, so the resolver treats a valid check
/// as *supporting* evidence and still requires a context anchor (see the Nigeria
/// pack's `scoring` module). Codes are the CBN/NIBSS NIP codes current as of the
/// `NOTICE`-linked sources; a deployment can override the set if the NIBSS table
/// changes, without a core change.
pub const CBN_BANK_CODES: &[&str] = &[
    "011", // First Bank of Nigeria
    "044", // Access Bank
    "058", // Guaranty Trust Bank (GTBank)
    "057", // Zenith Bank
    "033", // United Bank for Africa (UBA)
    "070", // Fidelity Bank
    "232", // Sterling Bank
    "035", // Wema Bank
    "063", // Access Bank (legacy Diamond Bank code)
    "076", // Polaris Bank (legacy Skye Bank code)
    "023", // Citibank Nigeria
    "050", // Ecobank Nigeria
    "214", // First City Monument Bank (FCMB)
    "103", // Globus Bank
    "082", // Keystone Bank
    "301", // Jaiz Bank
    "032", // Union Bank of Nigeria
    "215", // Unity Bank
    "221", // Stanbic IBTC Bank
    "068", // Standard Chartered Bank Nigeria
];

/// Build all detectors for the Nigeria pack.
pub fn build() -> Vec<Box<dyn Detector>> {
    let bank_codes: Vec<String> = CBN_BANK_CODES.iter().map(|s| s.to_string()).collect();

    let regex_rules = vec![
        RegexRule::new(EntityKind::NgNin, "ng_nin", NG_NIN),
        RegexRule::new(EntityKind::NgBvn, "ng_bvn", NG_BVN),
        RegexRule::new(EntityKind::NgTinNrs, "ng_tin_nrs", NG_TIN_NRS),
        RegexRule::new(EntityKind::NgTinJtb, "ng_tin_jtb", NG_TIN_JTB),
        RegexRule::new(EntityKind::NgTaxId2026, "ng_tax_id_2026", NG_TAX_2026),
        RegexRule::new(EntityKind::NgPhone, "ng_phone_e164", NG_PHONE_E164),
        RegexRule::new(EntityKind::NgPhone, "ng_phone_national", NG_PHONE_NATIONAL),
    ];

    vec![
        Box::new(RegexDetector::new("ng_regex", regex_rules)),
        Box::new(ChecksumDetector::new(
            sheeled_detect::all_card_schemes(),
            bank_codes,
        )),
    ]
}
