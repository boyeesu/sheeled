use crate::entity::{EntityKind, Sensitivity};
use crate::span::Span;
use serde::{Deserialize, Serialize};

/// The result of resolving a candidate: something Sheeled is willing to assert.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Finding {
    pub entity: EntityKind,
    pub span: Span,
    pub confidence: crate::resolver::Confidence,
    pub jurisdiction: crate::jurisdiction::Jurisdiction,
    pub sensitivity: Sensitivity,
    /// Why this fired, for auditability.
    pub rationale: Vec<EvidenceSummary>,
    /// Present when the underlying format is not authoritatively confirmed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub uncertainty: Option<crate::pack::Uncertainty>,
}

impl Finding {
    pub fn slice<'a>(&self, text: &'a str) -> &'a str {
        self.span.slice(text)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct EvidenceSummary {
    pub kind: String,
    pub detail: String,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::resolver::Confidence;

    #[test]
    fn finding_slices_text() {
        let text = "NIN 13478900989 end";
        let f = Finding {
            entity: EntityKind::NgNin,
            span: Span::new(4, 15),
            confidence: Confidence::High,
            jurisdiction: crate::jurisdiction::Jurisdiction::NG,
            sensitivity: Sensitivity::Personal,
            rationale: vec![],
            uncertainty: None,
        };
        assert_eq!(f.slice(text), "13478900989");
    }
}
