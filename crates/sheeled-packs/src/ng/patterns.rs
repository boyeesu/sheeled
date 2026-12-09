//! Every regex the Nigeria pack uses.
//!
//! Word boundaries are used throughout so that a longer digit run is not
//! partially matched. Where an entity has no checksum, the pattern alone is
//! deliberately permissive; the anchor and resolver do the real work.

/// National Identification Number: 11 digits, non-zero lead, no checksum.
pub const NG_NIN: &str = r"\b[1-9]\d{10}\b";

/// Bank Verification Number: 11 digits, no checksum.
///
/// Indistinguishable from a NIN by format; the anchor and resolver decide.
pub const NG_BVN: &str = r"\b\d{11}\b";
/// Legacy NRS (ex-FIRS) TIN: 8 digits, optional hyphen, 4-digit office code.
pub const NG_TIN_NRS: &str = r"\b\d{8}-?\d{4}\b";

/// Unified JTB TIN: 10 digits, no checksum.
pub const NG_TIN_JTB: &str = r"\b\d{10}\b";

/// Nigeria Revenue Service Tax ID issued from 1 January 2026: 13 digits.
pub const NG_TAX_2026: &str = r"\b\d{13}\b";

/// Bank account number: 10 digits, checked with the published CBN algorithm.
pub const NG_NUBAN: &str = r"\b\d{10}\b";

/// Phone number in E.164 form.
///
/// Nigeria's mobile national significant number is 10 digits, so the E.164
/// form is `+234` followed by 10 digits.
pub const NG_PHONE_E164: &str = r"\+234[789][01]\d{8}";

/// Phone number in national form with the trunk prefix.
pub const NG_PHONE_NATIONAL: &str = r"\b0[789][01]\d{8}\b";
