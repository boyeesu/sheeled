//! Ghana pack patterns.

/// Ghana Card PIN: `GHA` prefix, an 8- or 9-digit serial, one check character.
/// Rendered with or without hyphens.
///
/// The NIA's own example is `GHA-000000000-0` (nine-digit serial), but the
/// OECD's TIN specification and several validators record the serial as 8 or 9
/// digits, so both lengths are accepted. Non-citizen cards carry the holder's
/// ISO country code instead of `GHA` and are deliberately not matched; Sheeled
/// targets Ghanaian citizens' data.
pub const GH_CARD_PIN: &str = r"\bGHA-?\d{8,9}-?[0-9X]\b";

/// GRA Taxpayer Identification Number: a letter, seven digits, a check char.
pub const GH_GRA_TIN: &str = r"\b[A-Z]\d{7}\d[0-9X]\b";

/// Phone number in E.164 form. Ghana's NSN is 9 digits, leading 2 or 5.
pub const GH_PHONE_E164: &str = r"\+233[25]\d{8}";

/// Phone number in national form with the trunk prefix.
pub const GH_PHONE_NATIONAL: &str = r"\b0[25]\d{8}\b";
