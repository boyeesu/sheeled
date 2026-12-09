use serde::{Deserialize, Serialize};

/// An ISO 3166-1 alpha-2 jurisdiction Sheeled has rules for.
///
/// `Unknown` exists so that detection can still run on text with no resolvable
/// origin; policy then treats it conservatively.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[non_exhaustive]
pub enum Jurisdiction {
    NG,
    KE,
    ZA,
    GH,
    EG,
    RW,
    MA,
    SN,
    ET,
    TZ,
    UG,
    /// Detected, but not attributable to a jurisdiction Sheeled knows.
    Unknown,
}

impl std::fmt::Display for Jurisdiction {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.code())
    }
}

impl Jurisdiction {
    pub fn code(&self) -> &'static str {
        match self {
            Jurisdiction::NG => "NG",
            Jurisdiction::KE => "KE",
            Jurisdiction::ZA => "ZA",
            Jurisdiction::GH => "GH",
            Jurisdiction::EG => "EG",
            Jurisdiction::RW => "RW",
            Jurisdiction::MA => "MA",
            Jurisdiction::SN => "SN",
            Jurisdiction::ET => "ET",
            Jurisdiction::TZ => "TZ",
            Jurisdiction::UG => "UG",
            Jurisdiction::Unknown => "XX",
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        match code.to_ascii_uppercase().as_str() {
            "NG" => Some(Jurisdiction::NG),
            "KE" => Some(Jurisdiction::KE),
            "ZA" => Some(Jurisdiction::ZA),
            "GH" => Some(Jurisdiction::GH),
            "EG" => Some(Jurisdiction::EG),
            "RW" => Some(Jurisdiction::RW),
            "MA" => Some(Jurisdiction::MA),
            "SN" => Some(Jurisdiction::SN),
            "ET" => Some(Jurisdiction::ET),
            "TZ" => Some(Jurisdiction::TZ),
            "UG" => Some(Jurisdiction::UG),
            "XX" => Some(Jurisdiction::Unknown),
            _ => None,
        }
    }

    /// Whether this jurisdiction has ratified the AU Malabo Convention.
    ///
    /// Relevant because some regimes (notably Kenya's transfer regulations)
    /// treat Malabo ratifiers as offering "appropriate safeguards".
    pub fn ratified_malabo(&self) -> bool {
        match self {
            Jurisdiction::GH => true, // Ghana, 2019
            Jurisdiction::RW => true, // Rwanda, 2019
            Jurisdiction::SN => true, // Senegal, 2016
            Jurisdiction::TZ => true, // Tanzania
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips() {
        assert_eq!(Jurisdiction::from_code("ng"), Some(Jurisdiction::NG));
        assert_eq!(Jurisdiction::NG.code(), "NG");
    }

    #[test]
    fn malabo_flags() {
        assert!(Jurisdiction::GH.ratified_malabo());
        assert!(!Jurisdiction::NG.ratified_malabo());
    }
}
