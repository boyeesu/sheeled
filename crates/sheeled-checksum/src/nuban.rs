//! The Central Bank of Nigeria NUBAN check digit.
//!
//! Introduced by CBN circular of 30 August 2010; the check-digit rule was
//! published on 27 April 2011.
//!
//! A 10-digit NUBAN is a 9-digit serial chosen by the bank plus one check
//! digit. The check digit is computed over the **3-digit CBN bank code
//! concatenated with the 9-digit serial** (12 digits) using the repeating
//! weights `3,7,3,3,7,3,3,7,3,3,7,3`.
//!
//! Because the bank code is not part of the account number, a NUBAN can pass
//! the check under whichever bank code happens to fit. That makes the checksum
//! *weak*: for a fixed account, each candidate bank code independently yields a
//! ~1-in-10 chance of matching, so retrying a list of `n` codes lets an
//! arbitrary 10-digit number validate with probability `1 - 0.9^n` — about 60%
//! for the ten codes Sheeled ships. The checksum therefore cannot stand alone;
//! the resolver requires a context anchor and treats a valid check as
//! supporting evidence. Passing the check does not prove the account exists or
//! who owns it.

/// The repeating weight pattern applied to `bank_code ++ serial`.
pub const NUBAN_WEIGHTS: [u32; 12] = [3, 7, 3, 3, 7, 3, 3, 7, 3, 3, 7, 3];

/// Computes the NUBAN check digit for a 3-digit bank code and 9-digit serial.
///
/// Returns `None` if either argument has the wrong shape.
pub fn nuban_check_digit(bank_code: &str, serial: &str) -> Option<u8> {
    if bank_code.len() != 3 || serial.len() != 9 {
        return None;
    }
    let combined = format!("{bank_code}{serial}");
    if combined.len() != 12 {
        return None;
    }

    let mut sum = 0u32;
    for (i, ch) in combined.chars().enumerate() {
        let d = ch.to_digit(10)?;
        sum += d * NUBAN_WEIGHTS[i];
    }

    // (10 - (sum mod 10)) mod 10; a result of 10 becomes 0.
    Some(((10 - (sum % 10)) % 10) as u8)
}

/// Validates a 10-digit NUBAN against a known bank code.
///
/// The bank code is required because it is not embedded in the account number.
pub fn nuban_valid(account: &str, bank_code: &str) -> bool {
    if account.len() != 10 || !account.chars().all(|c| c.is_ascii_digit()) {
        return false;
    }
    let serial = &account[..9];
    let check = &account[9..10];
    match nuban_check_digit(bank_code, serial) {
        Some(cd) => cd.to_string() == check,
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn worked_example_from_cbn_circular() {
        // bank code 058, serial 012345678 -> weighted sum 215 -> check digit 5
        let cd = nuban_check_digit("058", "012345678").unwrap();
        assert_eq!(cd, 5);
        assert!(nuban_valid("0123456785", "058"));
    }

    #[test]
    fn rejects_wrong_bank_code() {
        // The same account validated against a different bank code must fail,
        // because the bank code feeds the weights.
        assert!(!nuban_valid("0123456785", "011"));
    }

    #[test]
    fn rejects_bad_check_digit() {
        assert!(!nuban_valid("0123456789", "058"));
    }

    #[test]
    fn rejects_wrong_shape() {
        assert!(nuban_check_digit("58", "012345678").is_none());
        assert!(nuban_check_digit("058", "01234567").is_none());
        assert!(!nuban_valid("01234567", "058"));
    }
}
