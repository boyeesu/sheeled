//! Anchor vocabulary for the Nigeria pack.
//!
//! These are the keywords whose proximity turns a bare digit string into a
//! confident detection. They are matched case-insensitively as whole tokens.

/// Keywords that anchor a NIN.
pub const NIN_ANCHORS: &[&str] = &[
    "NIN",
    "NIMC",
    "national-identification",
    "identity-number",
    "nin-number",
];

/// Keywords that anchor a BVN.
pub const BVN_ANCHORS: &[&str] = &["BVN", "bank-verification", "verification-number"];

/// Keywords that anchor a TIN in any of its three formats.
pub const TIN_ANCHORS: &[&str] = &[
    "TIN",
    "tax-id",
    "tax-identification",
    "taxpayer",
    "FIRS",
    "NRS",
    "JRB",
];

/// Keywords that anchor a bank account number.
pub const NUBAN_ANCHORS: &[&str] = &["account", "account-number", "acct", "nuban", "bank-account"];

/// Keywords that anchor a card number.
pub const CARD_ANCHORS: &[&str] = &["card", "card-number", "PAN", "expiry", "cvv"];
