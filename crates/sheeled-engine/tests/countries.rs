//! Integration tests for the Kenya, South Africa, Ghana and Egypt packs, and
//! for the multi-jurisdiction engine.

use sheeled_core::{Confidence, EntityKind, Jurisdiction};
use sheeled_engine::{Engine, EngineConfig};

fn engine() -> Engine {
    Engine::new(EngineConfig::default())
}

fn za() -> Engine {
    Engine::new(EngineConfig {
        jurisdictions: vec![Jurisdiction::ZA],
        ..Default::default()
    })
}

fn ke() -> Engine {
    Engine::new(EngineConfig {
        jurisdictions: vec![Jurisdiction::KE],
        ..Default::default()
    })
}

fn gh() -> Engine {
    Engine::new(EngineConfig {
        jurisdictions: vec![Jurisdiction::GH],
        ..Default::default()
    })
}

fn eg() -> Engine {
    Engine::new(EngineConfig {
        jurisdictions: vec![Jurisdiction::EG],
        ..Default::default()
    })
}

// --- South Africa ---------------------------------------------------------

#[test]
fn sa_id_fires_on_checksum_without_anchor() {
    let out = za().scan("Reference 9807055009087 on file.");
    let hit = out.iter().find(|f| f.entity == EntityKind::SaIdNumber);
    assert!(hit.is_some(), "SA ID should fire on Luhn + structure");
    assert_eq!(hit.unwrap().confidence, Confidence::High);
}

#[test]
fn sa_id_with_bad_luhn_does_not_fire() {
    let out = za().scan("Reference 9807055009080 on file.");
    assert!(!out.iter().any(|f| f.entity == EntityKind::SaIdNumber));
}

#[test]
fn sa_phone_fires() {
    let out = za().scan("Call +27711234567 now.");
    assert!(out.iter().any(|f| f.entity == EntityKind::SaPhone));
}

#[test]
fn sa_tax_ref_needs_anchor() {
    // Bare 10 digits must not fire as a SARS tax reference.
    let bare = za().scan("value 1234567890 here");
    assert!(!bare.iter().any(|f| f.entity == EntityKind::SaTaxRef));
    // With the keyword it should.
    let anchored = za().scan("SARS tax reference 1234567890 filed");
    assert!(anchored.iter().any(|f| f.entity == EntityKind::SaTaxRef));
}

// --- Kenya ----------------------------------------------------------------

#[test]
fn ke_national_id_requires_anchor() {
    let bare = ke().scan("count 12345678 items");
    assert!(!bare.iter().any(|f| f.entity == EntityKind::KeNationalId));

    let anchored = ke().scan("National ID 12345678 on the form");
    assert!(anchored
        .iter()
        .any(|f| f.entity == EntityKind::KeNationalId));
}

#[test]
fn ke_kra_pin_fires_with_anchor() {
    let out = ke().scan("KRA PIN P000591096X provided");
    assert!(out.iter().any(|f| f.entity == EntityKind::KeKraPin));
}

#[test]
fn ke_phone_fires() {
    let out = ke().scan("Reach me on +254712123456");
    assert!(out.iter().any(|f| f.entity == EntityKind::KePhone));
}

#[test]
fn ke_phone_does_not_fire_on_a_nuban_shaped_number() {
    // 0123456785 is a Nigerian NUBAN shape; it must not be read as a Kenyan
    // phone just because it starts with 01.
    let out = ke().scan("account 0123456785 on file");
    assert!(!out.iter().any(|f| f.entity == EntityKind::KePhone));
}

#[test]
fn ke_mpesa_paybill_needs_keyword() {
    let bare = ke().scan("amount 247247 paid");
    assert!(!bare.iter().any(|f| f.entity == EntityKind::KeMpesaPaybill));

    let anchored = ke().scan("paybill 247247 for the deposit");
    assert!(anchored
        .iter()
        .any(|f| f.entity == EntityKind::KeMpesaPaybill));
}

// --- Ghana ----------------------------------------------------------------

#[test]
fn gh_card_pin_fires_on_prefix() {
    // The GHA- prefix is distinctive; no anchor required.
    let out = gh().scan("Card GHA-123456789-1 recorded");
    let hit = out.iter().find(|f| f.entity == EntityKind::GhCardPin);
    assert!(hit.is_some());
    // It is capped at Medium because the check character is unconfirmed.
    assert_eq!(hit.unwrap().confidence, Confidence::Medium);
    assert!(hit.unwrap().uncertainty.is_some());
}

#[test]
fn gh_card_pin_accepts_eight_or_nine_digit_serial() {
    // The NIA shows a 9-digit serial; the OECD TIN spec records 8 or 9, so both
    // must fire. Sources disagree on the length, not on the GHA- prefix.
    for doc in [
        "Card GHA-12345678-1 recorded",
        "Card GHA-123456789-1 recorded",
    ] {
        let out = gh().scan(doc);
        assert!(
            out.iter().any(|f| f.entity == EntityKind::GhCardPin),
            "Ghana Card PIN should fire on {doc:?}"
        );
    }
}

#[test]
fn gh_phone_fires() {
    let out = gh().scan("Call +233231234567");
    assert!(out.iter().any(|f| f.entity == EntityKind::GhPhone));
}

// --- Egypt ----------------------------------------------------------------

#[test]
fn eg_national_id_fires_on_structure() {
    // 2 | 82-04-27 | 03 | 3784 | 6 -> 1900s, valid date, governorate 03.
    let out = eg().scan("National ID 28204270337846 on the record");
    assert!(out.iter().any(|f| f.entity == EntityKind::EgNationalId));
}

#[test]
fn eg_national_id_rejects_impossible_date() {
    // Month 13 is impossible even though the shape is right.
    let out = eg().scan("value 28213270337846 here");
    assert!(!out.iter().any(|f| f.entity == EntityKind::EgNationalId));
}

#[test]
fn eg_phone_fires() {
    let out = eg().scan("Call +201001234567");
    assert!(out.iter().any(|f| f.entity == EntityKind::EgPhone));
}

// --- Multi-jurisdiction ---------------------------------------------------

#[test]
fn all_packs_load() {
    let e = engine();
    let j = e.jurisdictions();
    for expected in [
        Jurisdiction::NG,
        Jurisdiction::KE,
        Jurisdiction::ZA,
        Jurisdiction::GH,
        Jurisdiction::EG,
    ] {
        assert!(
            j.contains(&expected),
            "missing pack for {}",
            expected.code()
        );
    }
}

#[test]
fn default_engine_detects_across_countries() {
    let e = engine();
    // One scan should find a South African ID and a Kenyan phone at once.
    let out = e.scan("ID 9807055009087 and phone +254712123456");
    assert!(out.iter().any(|f| f.entity == EntityKind::SaIdNumber));
    assert!(out.iter().any(|f| f.entity == EntityKind::KePhone));
}

#[test]
fn jurisdiction_restricted_scan_ignores_other_countries() {
    let e = engine();
    let out = e.scan_jurisdiction("ID 9807055009087", Jurisdiction::KE);
    assert!(!out.iter().any(|f| f.entity == EntityKind::SaIdNumber));
}

// --- Transfer policy per jurisdiction -------------------------------------

#[test]
fn transfer_decisions_differ_by_jurisdiction() {
    use sheeled_policy::{PolicyDecision, PolicyEngine, PolicyInput, RegoPolicyEngine};

    let policy = RegoPolicyEngine::embedded().unwrap();

    // Nigeria -> Kenya: blocked without a basis.
    let mut ng = PolicyInput::new(Jurisdiction::NG);
    ng.destination_jurisdiction = Some(Jurisdiction::KE);
    assert!(policy.evaluate(&ng).unwrap().is_blocking());

    // Egypt -> anywhere: blocked without a licence.
    let mut eg = PolicyInput::new(Jurisdiction::EG);
    eg.destination_jurisdiction = Some(Jurisdiction::GH);
    assert!(policy.evaluate(&eg).unwrap().is_blocking());

    // Egypt -> with a licence: allowed.
    eg.legal_basis = Some("licence".to_string());
    assert_eq!(policy.evaluate(&eg).unwrap(), PolicyDecision::Allow);

    // Kenya -> Ghana (Malabo ratifier): allowed without further formality.
    let mut ke = PolicyInput::new(Jurisdiction::KE);
    ke.destination_jurisdiction = Some(Jurisdiction::GH);
    assert_eq!(policy.evaluate(&ke).unwrap(), PolicyDecision::Allow);
}
