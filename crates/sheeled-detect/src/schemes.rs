//! Card schemes recognised by Sheeled.
//!
//! A card number is detected by its BIN (Issuer Identification Number) prefix
//! plus a Luhn check, per ISO/IEC 7812. Sheeled never treats Luhn alone as
//! sufficient, because other identifiers (notably the South African ID number)
//! are also Luhn-valid.
//!
//! The ranges below are the well-known published ranges. They are broad — a
//! commercial deployment should refresh them from an authoritative BIN feed.

use crate::checksum_detector::CardScheme;
use sheeled_core::EntityKind;

/// The major international schemes, mapped to the generic `PaymentCard` entity.
pub fn international() -> Vec<CardScheme> {
    vec![
        CardScheme {
            name: "visa",
            entity: EntityKind::PaymentCard,
            bin_ranges: &[(400000, 499999)],
            lengths: &[13, 16, 19],
        },
        CardScheme {
            name: "mastercard",
            entity: EntityKind::PaymentCard,
            bin_ranges: &[(510000, 559999), (222100, 272099)],
            lengths: &[16],
        },
        CardScheme {
            name: "amex",
            entity: EntityKind::PaymentCard,
            bin_ranges: &[(340000, 349999), (370000, 379999)],
            lengths: &[15],
        },
        CardScheme {
            name: "discover",
            entity: EntityKind::PaymentCard,
            bin_ranges: &[(601100, 601199), (622126, 622925), (644000, 659999)],
            lengths: &[16, 19],
        },
        CardScheme {
            name: "unionpay",
            entity: EntityKind::PaymentCard,
            bin_ranges: &[(620000, 629999)],
            lengths: &[16, 17, 18, 19],
        },
        CardScheme {
            name: "maestro",
            entity: EntityKind::PaymentCard,
            bin_ranges: &[
                (501800, 501899),
                (502000, 502099),
                (503800, 503899),
                (589300, 589399),
                (630400, 630499),
                (675900, 675999),
                (676100, 676399),
            ],
            lengths: &[12, 13, 14, 15, 16, 17, 18, 19],
        },
    ]
}

/// The Verve scheme (Interswitch, Nigeria) and other African schemes.
pub fn african() -> Vec<CardScheme> {
    vec![CardScheme {
        name: "verve",
        entity: EntityKind::NgVerveCard,
        bin_ranges: &[(506099, 506198), (650002, 650027), (507865, 507964)],
        lengths: &[16, 18, 19],
    }]
}

/// Every scheme, with the more specific African schemes listed first so they
/// win when ranges overlap.
pub fn all() -> Vec<CardScheme> {
    let mut v = african();
    v.extend(international());
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn visa_range_covers_classic_prefixes() {
        let v = international();
        let visa = v.iter().find(|s| s.name == "visa").unwrap();
        assert!(visa
            .bin_ranges
            .iter()
            .any(|(lo, hi)| 424242 >= *lo && 424242 <= *hi));
    }

    #[test]
    fn african_schemes_come_first() {
        let all = all();
        assert_eq!(all[0].name, "verve");
    }
}
