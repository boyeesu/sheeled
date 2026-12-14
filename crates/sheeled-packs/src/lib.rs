//! Country packs.
//!
//! A country pack implements `CountryPack`: it says which detectors run, how
//! findings score, and which formats are not authoritatively confirmed. Adding
//! a country means adding a module here — no changes to the core.

use sheeled_core::CountryPack;

pub mod eg;
pub mod et;
pub mod gh;
pub mod ke;
pub mod ma;
pub mod ng;
pub mod rw;
pub mod simple;
pub mod sn;
pub mod tz;
pub mod ug;
pub mod za;

/// Look up a registered pack by ISO 3166-1 alpha-2 code.
pub fn pack_for(code: &str) -> Option<Box<dyn CountryPack>> {
    match code.to_ascii_uppercase().as_str() {
        "NG" => Some(Box::new(ng::NigeriaPack::new())),
        "KE" => Some(Box::new(ke::KenyaPack::new())),
        "ZA" => Some(Box::new(za::SouthAfricaPack::new())),
        "GH" => Some(Box::new(gh::GhanaPack::new())),
        "EG" => Some(Box::new(eg::EgyptPack::new())),
        "RW" => Some(Box::new(rw::pack())),
        "MA" => Some(Box::new(ma::pack())),
        "SN" => Some(Box::new(sn::pack())),
        "ET" => Some(Box::new(et::pack())),
        "TZ" => Some(Box::new(tz::pack())),
        "UG" => Some(Box::new(ug::pack())),
        _ => None,
    }
}

/// All packs Sheeled currently ships.
pub fn all_packs() -> Vec<Box<dyn CountryPack>> {
    vec![
        Box::new(ng::NigeriaPack::new()),
        Box::new(ke::KenyaPack::new()),
        Box::new(za::SouthAfricaPack::new()),
        Box::new(gh::GhanaPack::new()),
        Box::new(eg::EgyptPack::new()),
        Box::new(rw::pack()),
        Box::new(ma::pack()),
        Box::new(sn::pack()),
        Box::new(et::pack()),
        Box::new(tz::pack()),
        Box::new(ug::pack()),
    ]
}

/// Convenience: the union of every entity known to the registered packs, plus
/// the cross-cutting entities the engine detects for every jurisdiction, used
/// for documentation and tests.
pub fn all_entities() -> Vec<sheeled_core::EntityKind> {
    let mut v: Vec<_> = all_packs()
        .iter()
        .flat_map(|p| p.detectors())
        .flat_map(|d| d.entities().to_vec())
        .chain(cross_cutting_entities())
        .collect();
    v.sort_by_key(|e| e.label());
    v.dedup();
    v
}

/// Entities the engine's universal detectors find for *every* jurisdiction, so
/// no single country pack owns them: contact details and the unstructured
/// personal data (names, addresses) that only a model or gazetteer can support.
pub fn cross_cutting_entities() -> Vec<sheeled_core::EntityKind> {
    vec![
        sheeled_core::EntityKind::PhoneNumber,
        sheeled_core::EntityKind::EmailAddress,
        sheeled_core::EntityKind::Person,
        sheeled_core::EntityKind::Address,
    ]
}
