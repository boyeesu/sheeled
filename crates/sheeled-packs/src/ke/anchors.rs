//! Kenya anchor vocabulary.

/// Keywords that anchor a national ID.
pub const ID_ANCHORS: &[&str] = &[
    "ID",
    "national-id",
    "identity",
    "maisha",
    "namba",
    "id-number",
];

/// Keywords that anchor a KRA PIN.
pub const KRA_ANCHORS: &[&str] = &["KRA", "PIN", "tax", "taxpayer", "kra-pin"];

/// Keywords that anchor a paybill number.
pub const PAYBILL_ANCHORS: &[&str] = &["paybill", "pay-bill", "business-number"];

/// Keywords that anchor a till number.
pub const TILL_ANCHORS: &[&str] = &["till", "till-number", "buy-goods", "lipa"];
