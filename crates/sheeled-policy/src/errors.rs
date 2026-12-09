use sheeled_core::Jurisdiction;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum PolicyError {
    #[error("policy bundle not found: {0}")]
    NotFound(String),
    #[error("failed to load policy bundle {bundle}: {source}")]
    Load {
        bundle: String,
        #[source]
        source: Box<dyn std::error::Error + Send + Sync>,
    },
    #[error("failed to evaluate policy bundle {bundle}: {source}")]
    Eval {
        bundle: String,
        #[source]
        source: Box<dyn std::error::Error + Send + Sync>,
    },
    #[error("malformed policy decision: {0}")]
    Malformed(String),
    #[error("no bundle for jurisdiction {0}")]
    NoBundle(Jurisdiction),
}
