use thiserror::Error;

#[derive(Debug, Error)]
pub enum SheeledError {
    #[error("invalid span: {0}")]
    InvalidSpan(String),
    #[error("checksum error: {0}")]
    Checksum(String),
    #[error("policy error: {0}")]
    Policy(String),
    #[error("redaction error: {0}")]
    Redaction(String),
    #[error("audit error: {0}")]
    Audit(String),
    #[error("ner error: {0}")]
    Ner(String),
    #[error("configuration error: {0}")]
    Config(String),
    #[error("serialization error: {0}")]
    Serde(#[from] serde_json::Error),
}
