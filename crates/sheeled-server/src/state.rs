//! Shared application state.

use sheeled_api::SheeledGuardrail;
use sheeled_audit::AuditLog;
use sheeled_core::Jurisdiction;
use sheeled_engine::{Engine, EngineConfig};
use sheeled_policy::RegoPolicyEngine;
use sheeled_redact::RedactMode;
use std::sync::{Arc, Mutex};

/// Configuration for the server.
#[derive(Clone, Debug)]
pub struct ServerConfig {
    /// Jurisdictions to load. Empty means all shipped packs.
    pub jurisdictions: Vec<Jurisdiction>,
    /// Default origin jurisdiction for payloads with no explicit origin.
    pub origin: Jurisdiction,
    /// Default destination jurisdiction to evaluate transfers against.
    pub destination: Option<Jurisdiction>,
    /// Where the model traffic should be forwarded.
    pub upstream_base_url: Option<String>,
    /// Environment variable holding the upstream API key.
    pub upstream_api_key_env: String,
    /// Redaction mode.
    pub mode: RedactMode,
    /// Whether to block, redact, or merely observe policy blocks.
    pub enforcement: sheeled_api::evaluate::Enforcement,
}

impl Default for ServerConfig {
    fn default() -> Self {
        Self {
            jurisdictions: Vec::new(),
            origin: Jurisdiction::NG,
            destination: None,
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
    pub policy: Arc<RegoPolicyEngine>,
    pub engine: Arc<Engine>,
    pub config: Arc<ServerConfig>,
    pub http: reqwest::Client,
    /// The tamper-evident audit log.
    pub audit: Arc<Mutex<AuditLog>>,
}

impl AppState {
    pub fn new(config: ServerConfig) -> Result<Self, String> {
        let engine = Engine::new(EngineConfig {
            jurisdictions: config.jurisdictions.clone(),
            ..Default::default()
        });
        let policy = RegoPolicyEngine::embedded().map_err(|e| e.to_string())?;
        let guardrail = SheeledGuardrail::new(
            Engine::new(EngineConfig {
                jurisdictions: config.jurisdictions.clone(),
                ..Default::default()
            }),
            RegoPolicyEngine::embedded().map_err(|e| e.to_string())?,
            config.origin,
            config.mode,
            config.enforcement,
        );

        Ok(Self {
            guardrail: Arc::new(guardrail),
            policy: Arc::new(policy),
            engine: Arc::new(engine),
            config: Arc::new(config),
            http: reqwest::Client::new(),
            audit: Arc::new(Mutex::new(AuditLog::new())),
        })
    }

    /// The destination to evaluate against: the configured default, if any.
    pub fn destination(&self) -> Option<Jurisdiction> {
        self.config.destination
    }
}
