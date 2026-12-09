//! Egypt pack patterns.

/// Egyptian national ID: 14 digits beginning with a century digit (2 or 3).
pub const EG_NATIONAL_ID: &str = r"\b[23]\d{13}\b";

/// Phone number in E.164 form. Egypt's mobile NSN is 10 digits, leading 1.
pub const EG_PHONE_E164: &str = r"\+201[0-25]\d{8}";

/// Phone number in national form with the trunk prefix.
pub const EG_PHONE_NATIONAL: &str = r"\b01[0-25]\d{8}\b";

/// Meeza card BIN ranges. Only one is authoritatively confirmed.
pub const MEEZA_BINS: &[(u32, u32)] = &[(507803, 507803)];

/// Meeza card lengths.
pub const MEEZA_LENGTHS: &[usize] = &[16];
