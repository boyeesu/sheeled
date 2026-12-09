//! Kenya pack patterns.

/// National ID / Maisha Namba: 7 or 8 digits, sequential, no checksum.
///
/// Extremely collision-prone; the anchor and resolver do the real work.
pub const KE_NATIONAL_ID: &str = r"\b\d{7,8}\b";

/// KRA PIN: one leading letter (A individual, P entity), nine digits, trailing
/// letter. The trailing letter is not a verifiable checksum.
pub const KE_KRA_PIN: &str = r"\b[AP]\d{9}[A-Z]\b";

/// Phone number in E.164 form. Kenya's NSN is 9 digits: mobile numbers start
/// with 7, and the newer 1-series ranges are only 10x and 11x. Allocating the
/// whole `1`-prefix to Kenya overlaps ordinary 10-digit numbers such as
/// Nigerian NUBANs, so the 1-series is constrained to its real ranges.
pub const KE_PHONE_E164: &str = r"\+254(?:7\d{8}|1[01]\d{7})";

/// Phone number in national form with the trunk prefix.
pub const KE_PHONE_NATIONAL: &str = r"\b0(?:7\d{8}|1[01]\d{7})\b";

/// M-Pesa paybill / till: a short 5-6 digit business number. Only meaningful
/// with a nearby keyword.
pub const KE_MPESA_SHORTCODE: &str = r"\b\d{5,6}\b";
