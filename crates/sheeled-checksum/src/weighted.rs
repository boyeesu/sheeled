//! A generic weighted mod-11 checksum.
//!
//! Several identifiers use a weighted mod-11 check character, but the exact
//! convention for the remainder of 10 (the "overflow" case) varies by scheme:
//! some map it to the letter `X`, some to `0`, some to another character. This
//! module exposes the convention as a parameter rather than guessing.

/// How a mod-11 remainder of 10 is represented.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mod11Map {
    /// Remainder 10 becomes the letter `X`.
    X,
    /// Remainder 10 becomes the digit `0`.
    Zero,
    /// Remainder 10 becomes the given character.
    Char(char),
}

/// Computes a weighted mod-11 check character.
///
/// `digits` is the payload without the check character. `weights` is applied
/// positionally and must be at least as long as `digits`.
///
/// Returns `None` if lengths are wrong or a non-digit is present.
pub fn weighted_mod11(digits: &str, weights: &[u32], map: Mod11Map) -> Option<char> {
    if weights.len() < digits.len() || digits.is_empty() {
        return None;
    }

    let mut sum = 0u32;
    for (i, ch) in digits.chars().enumerate() {
        let d = ch.to_digit(10)?;
        sum += d * weights[i];
    }

    let remainder = 11 - (sum % 11);

    let out = match remainder {
        11 => '0',
        10 => match map {
            Mod11Map::X => 'X',
            Mod11Map::Zero => '0',
            Mod11Map::Char(c) => c,
        },
        r => char::from_digit(r, 10)?,
    };

    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn simple_case() {
        // weights of all 1s over "123": sum = 6, 11 - 6 = 5
        let out = weighted_mod11("123", &[1, 1, 1], Mod11Map::X).unwrap();
        assert_eq!(out, '5');
    }

    #[test]
    fn overflow_to_x() {
        // weights [2,1] over "91": sum = 9*2 + 1*1 = 19; 19 % 11 = 8; 11-8 = 3
        let out = weighted_mod11("91", &[2, 1], Mod11Map::X).unwrap();
        assert_eq!(out, '3');
    }

    #[test]
    fn rejects_non_digits() {
        assert!(weighted_mod11("12a", &[1, 1, 1], Mod11Map::X).is_none());
    }

    #[test]
    fn rejects_short_weights() {
        assert!(weighted_mod11("1234", &[1, 1], Mod11Map::X).is_none());
    }
}
