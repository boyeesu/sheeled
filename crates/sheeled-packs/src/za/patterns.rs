//! South Africa pack patterns.

/// The 13-digit ID number: `YYMMDD SSSS C A Z`, Luhn-checked.
pub const ZA_ID_NUMBER: &str = r"\b\d{13}\b";

/// SARS Income Tax Reference Number: 10 digits, typically leading 0-3 or 9.
pub const ZA_TAX_REF: &str = r"\b[0-39]\d{9}\b";

/// South African passport: no fixed published pattern; matched loosely only in
/// the presence of a keyword.
pub const ZA_PASSPORT: &str = r"\b[A-Z]\d{8}\b";

/// Phone number in E.164 form. South African mobile NSN is 9 digits, leading 6-8.
pub const ZA_PHONE_E164: &str = r"\+27[6-8]\d{8}";

/// Phone number in national form with the trunk prefix.
pub const ZA_PHONE_NATIONAL: &str = r"\b0[6-8]\d{8}\b";
