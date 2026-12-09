//! Value generators for Sheeled's entities.
//!
//! Each generator produces a *plausible, and where a checksum exists,
//! checksum-valid* value for an [`EntityKind`]. The checksum-bearing ones call
//! the same functions the detection engine uses
//! ([`sheeled_checksum`]), so a generated NUBAN or South African ID validates
//! by construction — there is no second, drifting implementation of the
//! algorithm in the generator.

use crate::rng::Rng;
use sheeled_checksum::{luhn_check_digit, nuban_check_digit};
use sheeled_core::EntityKind;

/// One generated value: what it is, and the literal text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Generated {
    pub entity: EntityKind,
    pub text: String,
}

/// CBN bank codes used to build valid NUBANs.
///
/// This is the *engine's own* list, borrowed directly so the generator and the
/// detector can never drift apart: a number the generator calls a valid NUBAN
/// is exactly one the detector will accept.
fn ng_bank_codes() -> &'static [&'static str] {
    sheeled_packs::ng::detectors::CBN_BANK_CODES
}

/// Street names used to build plausible addresses across the target countries.
const STREET_NAMES: &[&str] = &[
    // Nigeria
    "Adeola Odeku",
    "Awolowo",
    "Broad",
    "Marina",
    "Ikorodu",
    "Ahmadu Bello",
    // Kenya
    "Kenyatta",
    "Moi",
    "Ngong",
    "Tom Mboya",
    // Ghana
    "Nkrumah",
    "Oxford",
    "Independence",
    // South Africa / Egypt / generic
    "Nelson Mandela",
    "Vine",
    "El Nasr",
    "Corniche",
];

/// Street types the address detector recognises.
const STREET_KINDS: &[&str] = &[
    "Street",
    "Road",
    "Avenue",
    "Close",
    "Crescent",
    "Drive",
    "Way",
    "Lane",
    "Terrace",
    "Boulevard",
];

/// Generate one value of the given entity.
pub fn generate(entity: EntityKind, rng: &mut Rng) -> Generated {
    let text = match entity {
        EntityKind::NgNin => rng.nonzero_digit().to_string() + &rng.digits(10),
        EntityKind::NgBvn => rng.digits(11),
        EntityKind::NgTinNrs => {
            let head = rng.digits(8);
            let office = rng.digits(4);
            if rng.chance(1, 2) {
                format!("{head}-{office}")
            } else {
                format!("{head}{office}")
            }
        }
        EntityKind::NgTinJtb => rng.digits(10),
        EntityKind::NgTaxId2026 => rng.digits(13),
        EntityKind::NgNuban => {
            let bank = *rng.pick(ng_bank_codes());
            let serial = rng.digits(9);
            let check = nuban_check_digit(bank, &serial).expect("9 digits is a valid serial");
            format!("{serial}{check}")
        }
        EntityKind::NgPhone => {
            let prefix = *rng.pick(&["803", "806", "703", "706", "813", "810", "903"]);
            format!("+234{prefix}{}", rng.digits(7))
        }
        // Verve's published BIN range is 506099-506198, so the six-digit BIN
        // must fall inside it. A number here is a Verve card whether or not the
        // text says so.
        EntityKind::NgVerveCard => {
            let bin = 506_099 + rng.below(100); // 506099..=506198
            card(rng, &format!("{bin}"))
        }
        // AfriGo has no published BIN, so it cannot be produced from a bare
        // number; the generator emits a *generic* payment card, and the engine
        // will report whatever scheme the BIN belongs to. Expectations in the
        // regression corpus account for this.
        EntityKind::NgAfriGoCard | EntityKind::PaymentCard => {
            // A Mastercard-range BIN (510000-559999), outside every African
            // scheme, so the engine reports `PAYMENT_CARD` rather than Verve.
            let n = 510_000 + rng.below(50_000);
            let prefix = format!("{n}");
            card(rng, &prefix)
        }
        EntityKind::EgMeezaCard => card(rng, "507803"),

        EntityKind::KeNationalId => {
            // 7 or 8 digits.
            let len = if rng.chance(1, 2) { 8 } else { 7 };
            rng.nonzero_digit().to_string() + &rng.digits(len - 1)
        }
        EntityKind::KeKraPin => {
            let head = if rng.chance(1, 2) { 'A' } else { 'P' };
            format!("{head}{}{}", rng.digits(9), rng.letter())
        }
        EntityKind::KePhone => {
            let prefix = *rng.pick(&["7", "11", "10"]);
            match prefix {
                "7" => format!("+2547{}", rng.digits(8)),
                other => format!("+254{other}{}", rng.digits(7)),
            }
        }
        EntityKind::KeMpesaPaybill => {
            // Paybills are commonly 5 digits.
            rng.digits(5)
        }
        EntityKind::KeMpesaTill => {
            // Tills are commonly 6 digits.
            rng.digits(6)
        }

        EntityKind::SaIdNumber => sa_id(rng),
        EntityKind::SaTaxRef => {
            // 10 digits, leading digit must be one the ZA pack accepts.
            let head = *rng.pick(&['0', '1', '2', '3', '9']);
            format!("{head}{}", rng.digits(9))
        }
        EntityKind::SaPhone => {
            let prefix = *rng.pick(&["6", "7", "8"]);
            format!("+27{prefix}{}", rng.digits(8))
        }
        EntityKind::SaPassport => format!("{}{}", rng.letter(), rng.digits(8)),

        EntityKind::GhCardPin => {
            let tail = if rng.chance(1, 10) {
                "X".to_string()
            } else {
                rng.digit().to_string()
            };
            format!("GHA-{}-{tail}", rng.digits(9))
        }
        EntityKind::GhGraTin => {
            // Pattern: `[A-Z]\d{7}\d[0-9X]` — a letter, seven digits, one more
            // digit, then a check character.
            let tail = if rng.chance(1, 10) { 'X' } else { rng.digit() };
            format!("{}{}{}{tail}", rng.letter(), rng.digits(7), rng.digit())
        }
        EntityKind::GhPhone => {
            let prefix = *rng.pick(&["2", "5"]);
            format!("+233{prefix}{}", rng.digits(8))
        }

        EntityKind::EgNationalId => {
            // Century digit 2 (1900s) or 3 (2000s), then a plausible date.
            let century = if rng.chance(1, 2) { '2' } else { '3' };
            let yy = rng.below(100);
            let mm = 1 + rng.below(12);
            let dd = 1 + rng.below(28);
            format!(
                "{century}{yy:02}{mm:02}{dd:02}{}{}",
                rng.digits(2),
                rng.digits(5)
            )
        }
        EntityKind::EgPhone => {
            let prefix = *rng.pick(&["10", "11", "12", "15"]);
            format!("+20{prefix}{}", rng.digits(8))
        }

        EntityKind::RwNationalId => {
            // `[1-3](19|20)\d{2}[78]\d{10}`: holder status, birth year, gender.
            let holder = *rng.pick(&['1', '2', '3']);
            let century = *rng.pick(&["19", "20"]);
            let yy = rng.digits(2);
            let gender = *rng.pick(&['7', '8']);
            format!("{holder}{century}{yy}{gender}{}", rng.digits(10))
        }
        EntityKind::RwPhone => {
            // `+2507[2389]\d{7}`
            let d = *rng.pick(&['2', '3', '8', '9']);
            format!("+2507{d}{}", rng.digits(7))
        }
        EntityKind::MaCin => {
            // `[A-Z]{1,2}\d{5,6}`
            let letters = if rng.chance(1, 2) {
                rng.letter().to_string()
            } else {
                format!("{}{}", rng.letter(), rng.letter())
            };
            let digits = if rng.chance(1, 2) {
                rng.digits(5)
            } else {
                rng.digits(6)
            };
            format!("{letters}{digits}")
        }
        EntityKind::MaPhone => {
            // `+212[5-8]\d{8}`
            let d = *rng.pick(&['5', '6', '7', '8']);
            format!("+212{d}{}", rng.digits(8))
        }
        EntityKind::SnNin => {
            // Either `[12]\d{12}` (13) or `[12]\d{16}` (17).
            let head = *rng.pick(&['1', '2']);
            if rng.chance(1, 2) {
                format!("{head}{}", rng.digits(12))
            } else {
                format!("{head}{}", rng.digits(16))
            }
        }
        EntityKind::SnPhone => {
            // `+2217[015-9]\d{7}`
            let d = *rng.pick(&['0', '1', '5', '6', '7', '8', '9']);
            format!("+2217{d}{}", rng.digits(7))
        }
        EntityKind::EtFayda => rng.nonzero_digit().to_string() + &rng.digits(11),
        EntityKind::EtPhone => {
            // `+251[97]\d{8}`
            let d = *rng.pick(&['9', '7']);
            format!("+251{d}{}", rng.digits(8))
        }
        EntityKind::TzNida => {
            // `(19|20)\d{18}` — 20 digits, leading century.
            let century = *rng.pick(&["19", "20"]);
            format!("{century}{}", rng.digits(18))
        }
        EntityKind::TzPhone => {
            // `+255[67]\d{8}`
            let d = *rng.pick(&['6', '7']);
            format!("+255{d}{}", rng.digits(8))
        }
        EntityKind::UgNin => {
            // `C[MF][0-9A-Z]{12}`
            let mid = *rng.pick(&['M', 'F']);
            let rest: String = (0..12)
                .map(|_| {
                    if rng.chance(1, 3) {
                        rng.letter()
                    } else {
                        rng.digit()
                    }
                })
                .collect();
            format!("C{mid}{rest}")
        }
        EntityKind::UgPhone => {
            // `+2567\d{8}`
            format!("+2567{}", rng.digits(8))
        }

        EntityKind::PhoneNumber => {
            // A generic, syntactically valid E.164 number.
            format!("+{}{}", rng.nonzero_digit(), rng.digits(11))
        }
        EntityKind::EmailAddress => {
            let local = format!("{}{}", rng.digits(4), rng.letter());
            format!("{local}@example.com")
        }
        EntityKind::Person => {
            // An African given name and surname, drawn from the same lists the
            // gazetteer uses so the two cannot drift.
            let given = *rng.pick(sheeled_ner::gazetteer::GIVEN_NAMES);
            let surname = *rng.pick(sheeled_ner::gazetteer::SURNAMES);
            format!("{given} {surname}")
        }
        EntityKind::Address => {
            // `<number> <street name> <street type>`, the shape the address
            // detector recognises on format.
            let number = 1 + rng.below(300);
            let street = *rng.pick(STREET_NAMES);
            let kind = *rng.pick(STREET_KINDS);
            format!("{number} {street} {kind}")
        }
        // `EntityKind` is `#[non_exhaustive]`; a variant added upstream without
        // a generator here falls back to a generic phone-shaped value so the
        // build keeps working. The coverage test in `entities` flags the gap.
        _ => format!("+{}{}", rng.nonzero_digit(), rng.digits(11)),
    };
    Generated { entity, text }
}

/// A Luhn-valid card number with the given prefix (BIN).
fn card(rng: &mut Rng, bin: &str) -> String {
    // 16 digits total including the Luhn check digit.
    let body_len = 16 - bin.len() - 1;
    let payload = format!("{bin}{}", rng.digits(body_len));
    match luhn_check_digit(&payload) {
        Some(d) => format!("{payload}{d}"),
        // Unreachable: payload is all digits. Fall back rather than panic.
        None => payload,
    }
}

/// A digit run of `len` digits that is **not** checksum-valid as a card or a
/// South African ID, for use as a negative example.
///
/// A purely random number collides with a real entity by chance — one in ten
/// 16-digit runs passes Luhn — and a "negative" that the engine legitimately
/// flags is a broken test, not a finding. This keeps drawing until it finds one
/// that no checksum claims.
pub fn non_colliding_digits(rng: &mut Rng, len: usize, allow_leading_zero: bool) -> String {
    for _ in 0..1000 {
        let s = if allow_leading_zero {
            rng.digits(len)
        } else {
            format!("{}{}", rng.nonzero_digit(), rng.digits(len - 1))
        };
        // Reject anything a checksum would accept.
        if sheeled_checksum::luhn_valid(&s) {
            continue;
        }
        // Reject anything that validates as a NUBAN under the known bank codes.
        let nuban_hit = ng_bank_codes().iter().any(|c| {
            s.len() == 10 && {
                let serial = &s[..9];
                sheeled_checksum::nuban_check_digit(c, serial)
                    .map(|d| d.to_string() == s[9..])
                    .unwrap_or(false)
            }
        });
        if nuban_hit {
            continue;
        }
        return s;
    }
    // Fallback: an obviously invalid run (repeated digit) that no checksum
    // accepts, so a negative case can never masquerade as a positive.
    "0".repeat(len)
}

/// A South African ID: `YYMMDD SSSS C A Z`, Luhn-valid, with a real date.
///
/// Layout is the widely published one: 6 date digits, 4 sequence digits, a
/// citizenship digit, a "usually 8" digit, then the Luhn check digit.
fn sa_id(rng: &mut Rng) -> String {
    let yy = rng.below(100);
    let mm = 1 + rng.below(12);
    let dd = 1 + rng.below(28);
    let seq = rng.digits(4);
    let citizenship = *rng.pick(&['0', '1']);
    let body = format!("{yy:02}{mm:02}{dd:02}{seq}{citizenship}8");
    match luhn_check_digit(&body) {
        Some(d) => format!("{body}{d}"),
        None => body,
    }
}

/// Every entity the generator can produce, in a stable order.
pub fn all_entities() -> Vec<EntityKind> {
    crate::entities::GENERATED_ENTITIES.to_vec()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::entities::GENERATED_ENTITIES;
    use sheeled_checksum::{luhn_valid, nuban_valid};

    #[test]
    fn every_entity_generates_nonempty_text() {
        let mut rng = Rng::new(1);
        for &e in GENERATED_ENTITIES {
            let g = generate(e, &mut rng);
            assert!(!g.text.is_empty(), "{e:?} produced empty text");
            assert_eq!(g.entity, e);
        }
    }

    #[test]
    fn nubans_are_checksum_valid() {
        let mut rng = Rng::new(2);
        for _ in 0..500 {
            let g = generate(EntityKind::NgNuban, &mut rng);
            // A NUBAN is `serial(9) + check(1)`; it must validate under the
            // bank code it was built with, which is one of the known codes.
            assert!(
                ng_bank_codes().iter().any(|c| nuban_valid(&g.text, c)),
                "{} is not NUBAN-valid under any bank code",
                g.text
            );
        }
    }

    #[test]
    fn cards_and_sa_ids_are_luhn_valid() {
        let mut rng = Rng::new(3);
        for _ in 0..500 {
            assert!(luhn_valid(&generate(EntityKind::SaIdNumber, &mut rng).text));
            assert!(luhn_valid(
                &generate(EntityKind::PaymentCard, &mut rng).text
            ));
            assert!(luhn_valid(
                &generate(EntityKind::NgVerveCard, &mut rng).text
            ));
            assert!(luhn_valid(
                &generate(EntityKind::EgMeezaCard, &mut rng).text
            ));
        }
    }

    #[test]
    fn lengths_match_the_published_formats() {
        let mut rng = Rng::new(4);
        let digit_len = |s: &str| s.chars().filter(|c| c.is_ascii_digit()).count();

        assert_eq!(generate(EntityKind::NgNin, &mut rng).text.len(), 11);
        assert_eq!(generate(EntityKind::NgBvn, &mut rng).text.len(), 11);
        assert_eq!(generate(EntityKind::NgNuban, &mut rng).text.len(), 10);
        assert_eq!(generate(EntityKind::SaIdNumber, &mut rng).text.len(), 13);
        assert_eq!(generate(EntityKind::EgNationalId, &mut rng).text.len(), 14);
        assert_eq!(generate(EntityKind::RwNationalId, &mut rng).text.len(), 16);
        assert_eq!(generate(EntityKind::TzNida, &mut rng).text.len(), 20);
        // UG NIN is `C[MF]` + 12 alphanumerics.
        assert_eq!(generate(EntityKind::UgNin, &mut rng).text.len(), 14);
        let _ = digit_len;
    }

    #[test]
    fn sa_id_dates_are_real_dates() {
        let mut rng = Rng::new(5);
        for _ in 0..200 {
            let g = generate(EntityKind::SaIdNumber, &mut rng);
            let mm: u32 = g.text[2..4].parse().unwrap();
            let dd: u32 = g.text[4..6].parse().unwrap();
            assert!((1..=12).contains(&mm));
            assert!((1..=28).contains(&dd));
        }
    }
}
