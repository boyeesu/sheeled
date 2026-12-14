//! Shared application state.

use sheeled_api::SheeledGuardrail;
use sheeled_audit::AuditLog;
use sheeled_core::Jurisdiction;
use sheeled_engine::{Engine, EngineConfig};
use sheeled_redact::RedactMode;
use std::sync::{Arc, Mutex};

/// Configuration for the server.
#[derive(Clone, Debug)]
pub struct ServerConfig {
    /// Jurisdictions to load. Empty means all shipped packs.
    pub jurisdictions: Vec<Jurisdiction>,
    /// Where the model traffic should be forwarded.
    pub upstream_base_url: Option<String>,
    /// Environment variable holding the upstream API key.
    pub upstream_api_key_env: String,
    /// Redaction mode.
    pub mode: RedactMode,
    /// Whether a detection blocks, is redacted, or is only observed.
    pub enforcement: sheeled_api::evaluate::Enforcement,
}

impl Default for ServerConfig {
    fn default() -> Self {
        Self {
            jurisdictions: Vec::new(),
            upstream_base_url: None,
            upstream_api_key_env: "OPENAI_API_KEY".to_string(),
            mode: RedactMode::Mask,
            enforcement: sheeled_api::evaluate::Enforcement::Block,
        }
    }
}

/// Shared state handed to every handler.
#[derive(Clone)]
pub struct AppState {
    pub guardrail: Arc<SheeledGuardrail>,
    pub engine: Arc<Engine>,
    pub config: Arc<ServerConfig>,
    pub http: reqwest::Client,
    /// The tamper-evident audit log.
    pub audit: Arc<Mutex<AuditLog>>,
}

impl AppState {
    pub fn new(config: ServerConfig) -> Result<Self, String> {
        let engine_config = EngineConfig {
            jurisdictions: config.jurisdictions.clone(),
            ..Default::default()
        };
        let engine = Engine::new(engine_config.clone());
        let guardrail =
            SheeledGuardrail::new(Engine::new(engine_config), config.mode, config.enforcement);

        Ok(Self {
            guardrail: Arc::new(guardrail),
            engine: Arc::new(engine),
            config: Arc::new(config),
            http: reqwest::Client::new(),
            audit: Arc::new(Mutex::new(AuditLog::new())),
        })
    }
}
