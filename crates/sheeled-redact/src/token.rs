//! Token generation for pseudonymisation.

/// The visual style of a generated token.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum TokenStyle {
    /// Angle brackets, e.g. `⟨NG_NIN_1⟩`.
    #[default]
    Angle,
    /// Pseudo-identifier, e.g. `PII_NG_NIN_1`.
    Pseudo,
}

/// Build a stable token for a value given a counter.
///
/// Stability is the caller's responsibility: the same value must be fed the
/// same counter. The `PseudonymMap` guarantees this by remembering mappings.
pub fn stable_token(style: TokenStyle, entity_label: &str, n: u32) -> String {
    match style {
        TokenStyle::Angle => format!("⟨{entity_label}_{n}⟩"),
        TokenStyle::Pseudo => format!("PII_{entity_label}_{n}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn angle_style() {
        assert_eq!(stable_token(TokenStyle::Angle, "NG_NIN", 1), "⟨NG_NIN_1⟩");
    }

    #[test]
    fn pseudo_style() {
        assert_eq!(
            stable_token(TokenStyle::Pseudo, "NG_NIN", 2),
            "PII_NG_NIN_2"
        );
    }
}
