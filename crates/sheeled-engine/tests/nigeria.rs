//! Integration tests for the Sheeled engine against the Nigeria pack.
//!
//! These are the false-positive tests the design calls for: for every entity
//! that fires, we assert that a near-miss does *not*. Bare digit strings that
//! collide with amounts, dates and serials must be suppressed unless a context
//! anchor or a checksum supports them.

use sheeled_core::{Confidence, EntityKind};
use sheeled_engine::{Engine, EngineConfig};

fn engine() -> Engine {
    Engine::new(EngineConfig::default())
}

// --- Positive cases -------------------------------------------------------

#[test]
fn nin_fires_with_anchor() {
    let out = engine().scan("Please verify the customer NIN 13478900989 on file.");
    assert!(out.iter().any(|f| f.entity == EntityKind::NgNin));
}

#[test]
fn bvn_fires_with_anchor() {
    let out = engine().scan("BVN: 22134567890 was provided at onboarding.");
    assert!(out.iter().any(|f| f.entity == EntityKind::NgBvn));
}

#[test]
fn nuban_fires_with_anchor_and_valid_checksum() {
    // 058 + 012345678 -> check digit 5 (CBN worked example). A NUBAN needs both
    // a valid checksum *and* a context anchor, because the bank code is not in
    // the account number, so the checksum alone collides with ~60% of 10-digit
    // strings (see `ng::scoring`).
    let out = engine().scan("Transfer to account 0123456785 immediately.");
    let hit = out.iter().find(|f| f.entity == EntityKind::NgNuban);
    assert!(hit.is_some(), "expected NUBAN detection with anchor");
    assert_eq!(hit.unwrap().confidence, Confidence::High);
    // The default engine loads every pack, so assert the NUBAN is not also
    // misread as another country's identifier.
    assert!(
        !out.iter().any(|f| f.entity == EntityKind::KePhone),
        "a NUBAN-shaped number must not be reported as a Kenyan phone"
    );
}

#[test]
fn nigerian_phone_fires() {
    let out = engine().scan("Call me on +2348021234567 tomorrow.");
    assert!(out.iter().any(|f| f.entity == EntityKind::NgPhone));
}

#[test]
fn verve_card_fires() {
    // 506099-range Verve BIN with a valid Luhn digit.
    // Build a valid Luhn number in the Verve range.
    let pan = with_luhn("506099123456789");
    let out = engine().scan(&format!("Card {pan} was charged."));
    assert!(
        out.iter()
            .any(|f| f.entity == EntityKind::NgVerveCard || f.entity == EntityKind::PaymentCard),
        "expected a card finding, got {out:?}"
    );
}

// --- Negative cases (the important ones) ----------------------------------

#[test]
fn bare_eleven_digits_without_anchor_is_not_a_nin_or_bvn() {
    // An 11-digit reference number with no NIN/BVN keyword must not fire.
    let out = engine().scan("Order reference 13478900989 was shipped.");
    assert!(!out.iter().any(|f| f.entity == EntityKind::NgNin));
    assert!(!out.iter().any(|f| f.entity == EntityKind::NgBvn));
}

#[test]
fn ten_digit_amount_is_not_a_nuban() {
    // 1,234,567,890 is an amount, not necessarily a valid NUBAN. If it does
    // not pass the check digit for any configured bank code, it must not fire.
    let out = engine().scan("Total transaction value: 1234567890 naira.");
    assert!(!out.iter().any(|f| f.entity == EntityKind::NgNuban));
}

#[test]
fn checksum_valid_ten_digits_without_anchor_is_not_a_nuban() {
    // 1000000000 happens to pass the NUBAN check for one of the shipped bank
    // codes (~60% of arbitrary 10-digit strings do). It has no anchor, so it is
    // an ordinary number, not a bank account.
    let out = engine().scan("Reference 1000000000 filed yesterday.");
    assert!(
        !out.iter().any(|f| f.entity == EntityKind::NgNuban),
        "a bare checksum-valid 10-digit number must not fire as NUBAN: {out:?}"
    );
}

#[test]
fn random_card_length_number_failing_luhn_is_not_a_card() {
    // 4242424242424241 fails the Luhn check and must be rejected.
    let out = engine().scan("Reference 4242424242424241 in the ledger.");
    assert!(!out.iter().any(|f| f.entity == EntityKind::PaymentCard));
}

#[test]
fn impossible_sa_id_is_rejected() {
    // Month 13 makes this structurally impossible.
    let out = engine().scan("ID 9813055009087 on the form.");
    assert!(!out.iter().any(|f| f.entity == EntityKind::SaIdNumber));
}

// --- Cross-cutting and anchor-regression cases -----------------------------

#[test]
fn email_address_is_detected() {
    // Email is personal data everywhere, so it must fire with no anchor and
    // regardless of which pack is loaded.
    let out = engine().scan("Write to ada.lovelace@example.co.uk for details.");
    assert!(
        out.iter().any(|f| f.entity == EntityKind::EmailAddress),
        "expected an email finding, got {out:?}"
    );
}

#[test]
fn e164_phone_is_detected_as_cross_cutting() {
    let out = engine().scan("Reach me on +318054070390 anytime.");
    assert!(
        out.iter().any(|f| f.entity == EntityKind::PhoneNumber),
        "expected a generic phone finding, got {out:?}"
    );
}

#[test]
fn jtb_tin_fires_with_a_tax_anchor() {
    // A 10-digit JTB TIN beside a tax keyword must fire. This regressed when no
    // detector emitted a JTB candidate at all.
    let out = engine().scan("Taxpayer FIRS number 4036176474 was filed.");
    assert!(
        out.iter().any(|f| f.entity == EntityKind::NgTinJtb),
        "expected a JTB TIN finding, got {out:?}"
    );
}

#[test]
fn hyphenated_anchor_matches_spaced_text() {
    // Rwanda lists `national-id` as an anchor; real text says "national ID".
    // The phrase must match across the space.
    let out = engine().scan("Her national ID is 1206183104154672.");
    assert!(
        out.iter().any(|f| f.entity == EntityKind::RwNationalId),
        "hyphenated anchor did not match spaced text, got {out:?}"
    );
}

// --- helpers --------------------------------------------------------------

/// Append the Luhn check digit to a payload, producing a valid number.
fn with_luhn(payload: &str) -> String {
    let mut sum = 0u32;
    let mut double = true;
    for ch in payload.chars().rev() {
        let mut d = ch.to_digit(10).unwrap();
        if double {
            d *= 2;
            if d > 9 {
                d -= 9;
            }
        }
        sum += d;
        double = !double;
    }
    let cd = (10 - (sum % 10)) % 10;
    format!("{payload}{cd}")
}
