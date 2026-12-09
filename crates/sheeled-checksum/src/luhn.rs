//! The Luhn algorithm (ISO/IEC 7812 Annex B).
//!
//! Used by payment cards and by South African 13-digit ID numbers.

/// Returns true if the digit string passes the Luhn check.
///
/// Non-digit characters cause a `false` result; callers should pre-strip
/// separators if they intend to accept them.
pub fn luhn_valid(digits: &str) -> bool {
    if digits.is_empty() {
        return false;
    }
    let mut sum = 0u32;
    let mut double = false;

    for ch in digits.chars().rev() {
        let d = match ch.to_digit(10) {
            Some(d) => d,
            None => return false,
        };
        let mut v = d;
        if double {
            v *= 2;
            if v > 9 {
                v -= 9;
            }
        }
        sum += v;
        double = !double;
    }

    sum.is_multiple_of(10)
}

/// Computes the Luhn check digit for a payload that does **not** yet include it.
///
/// Returns `None` if the payload contains a non-digit.
pub fn luhn_check_digit(payload: &str) -> Option<u8> {
    if payload.is_empty() {
        return None;
    }
    let mut sum = 0u32;
    // For the check digit, we double starting from the rightmost payload digit.
    let mut double = true;

    for ch in payload.chars().rev() {
        let mut d = ch.to_digit(10)?;
        if double {
            d *= 2;
            if d > 9 {
                d -= 9;
            }
        }
        sum += d;
        double = !double;
    }

    Some(((10 - (sum % 10)) % 10) as u8)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_valid_cards() {
        // Classic Luhn test vectors.
        assert!(luhn_valid("4242424242424242"));
        assert!(luhn_valid("5555555555554444"));
        assert!(luhn_valid("4111111111111111"));
    }

    #[test]
    fn known_invalid_cards() {
        assert!(!luhn_valid("4242424242424241"));
        assert!(!luhn_valid("1234567812345678"));
    }

    #[test]
    fn south_african_id_passes_luhn() {
        // Worked example from the research: SA citizen, born 1998-07-05,
        // 10th male registered that day.
        assert!(luhn_valid("9807055009087"));
    }

    #[test]
    fn check_digit_roundtrip() {
        let payload = "424242424242424";
        let cd = luhn_check_digit(payload).unwrap();
        assert_eq!(cd, 2);
        assert!(luhn_valid(&format!("{payload}{cd}")));
    }

    #[test]
    fn rejects_non_digits() {
        assert!(!luhn_valid("4242-4242-4242-4242"));
        assert!(!luhn_valid(""));
    }
}
