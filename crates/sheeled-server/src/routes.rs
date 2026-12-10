//! HTTP handlers.

use crate::state::AppState;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::Json;
use serde_json::json;
use sheeled_api::types::GuardrailRequest;
use sheeled_audit::{AuditFinding, DecisionKind};

/// Build the application router. Shared by the binary and by tests.
pub fn router(state: AppState) -> axum::Router {
    use axum::routing::{get, post};
    axum::Router::new()
        .route("/beta/litellm_basic_guardrail_api", post(litellm_guardrail))
        .route(
            "/v1/chat/completions",
            post(crate::openai::chat_completions),
        )
        .route("/evaluate", post(evaluate))
        .route("/audit", get(audit_export))
        .route("/audit/pubkey", get(audit_pubkey))
        .route("/healthz", get(healthz))
        .route("/packs", get(packs))
        .fallback(not_found)
        .with_state(state)
}

/// `POST /beta/litellm_basic_guardrail_api`
///
/// The LiteLLM Generic Guardrail API contract. Any gateway that speaks the
/// same shape can call this. A destination jurisdiction may be supplied via the
/// `x-sheeled-destination` header; otherwise the server's configured default is
/// used.
pub async fn litellm_guardrail(
    State(state): State<AppState>,
    headers: axum::http::HeaderMap,
    Json(req): Json<GuardrailRequest>,
) -> impl IntoResponse {
    let destination = headers
        .get("x-sheeled-destination")
        .and_then(|v| v.to_str().ok())
        .map(|s| s.trim().to_string())
        .or_else(|| req.destination_header())
        .and_then(|s| sheeled_core::Jurisdiction::from_code(&s))
        .or_else(|| state.destination());

    // A caller may declare the origin jurisdiction per request, so one instance
    // can evaluate transfers out of several countries.
    let origin = headers
        .get("x-sheeled-origin")
        .and_then(|v| v.to_str().ok())
        .map(|s| s.trim().to_string())
        .or_else(|| req.origin_header())
        .and_then(|s| sheeled_core::Jurisdiction::from_code(&s));

    let effective_origin = origin.unwrap_or_else(|| state.config.origin);
    let outcome = state
        .guardrail
        .evaluate_with_origin(&req, destination, origin);

    // Record the decision in the tamper-evident audit log. Only the entity
    // kinds, spans and the decision are stored, never the matched text.
    record_audit(&state, &req, effective_origin, destination, &outcome);

    tracing::debug!(
        action = ?outcome.response.action,
        findings = outcome.response.findings.len(),
        "guardrail evaluated"
    );
    Json(outcome.response)
}

/// Append an audit record for a guardrail evaluation.
fn record_audit(
    state: &AppState,
    req: &GuardrailRequest,
    origin: sheeled_core::Jurisdiction,
    destination: Option<sheeled_core::Jurisdiction>,
    outcome: &sheeled_api::GuardrailOutcome,
) {
    use sheeled_api::types::GuardrailAction;
    use sheeled_policy::PolicyDecision;

    let decision = match &outcome.response.action {
        GuardrailAction::Blocked => DecisionKind::Block,
        GuardrailAction::GuardrailIntervened => DecisionKind::RedactThenAllow,
        GuardrailAction::None => match &outcome.decision {
            PolicyDecision::Flag { .. } => DecisionKind::Flag,
            _ => DecisionKind::Allow,
        },
    };

    let reason = outcome.response.blocked_reason.clone();
    let findings: Vec<AuditFinding> = outcome
        .response
        .findings
        .iter()
        .map(|f| AuditFinding {
            entity: f.entity.clone(),
            start: f.start,
            end: f.end,
            confidence: f.confidence.clone(),
        })
        .collect();

    let request_id = req
        .litellm_call_id
        .clone()
        .unwrap_or_else(|| "unknown".to_string());

    let ts_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);

    if let Ok(mut log) = state.audit.lock() {
        log.append(sheeled_audit::AuditEntry {
            request_id,
            jurisdiction: origin.code().to_string(),
            destination: destination.map(|d| d.code().to_string()),
            decision,
            reason,
            findings,
            ts_ms,
        });
    }
}

/// `GET /audit` — export the audit log as JSON lines.
///
/// Records contain no raw personal data, so they are safe to export. A
/// deployment that needs to prove integrity to an auditor exports this plus the
/// public key via `GET /audit/pubkey`.
pub async fn audit_export(State(state): State<AppState>) -> impl IntoResponse {
    match state.audit.lock() {
        Ok(log) => match log.to_jsonl() {
            Ok(body) => (StatusCode::OK, body).into_response(),
            Err(e) => (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": e.to_string() })),
            )
                .into_response(),
        },
        Err(_) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": "audit lock poisoned" })),
        )
            .into_response(),
    }
}

/// `GET /audit/pubkey` — the Ed25519 public key, for offline verification.
pub async fn audit_pubkey(State(state): State<AppState>) -> impl IntoResponse {
    let hex = state
        .audit
        .lock()
        .map(|log| {
            log.verifying_key()
                .to_bytes()
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect::<String>()
        })
        .unwrap_or_default();
    Json(json!({ "ed25519_public_key": hex }))
}

/// `GET /healthz`
pub async fn healthz() -> impl IntoResponse {
    Json(json!({ "status": "ok" }))
}

/// `GET /packs` — the loaded country packs and their regulators.
pub async fn packs(State(state): State<AppState>) -> impl IntoResponse {
    let packs: Vec<_> = state
        .engine
        .jurisdictions()
        .into_iter()
        .map(|j| {
            json!({
                "code": j.code(),
                "malabo_ratified": j.ratified_malabo(),
            })
        })
        .collect();
    Json(json!({ "packs": packs }))
}

/// `POST /evaluate` — a plain scanning endpoint, returning findings only.
/// Useful for a gateway that wants to pre-scan without proxying traffic.
pub async fn evaluate(
    State(state): State<AppState>,
    Json(body): Json<serde_json::Value>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    let text = body
        .get("text")
        .and_then(|v| v.as_str())
        .ok_or_else(|| {
            (
                StatusCode::BAD_REQUEST,
                Json(json!({ "error": "missing `text` field" })),
            )
        })?
        .to_string();

    let findings = state.engine.scan(&text);
    let out: Vec<_> = findings
        .iter()
        .map(|f| {
            json!({
                "entity": f.entity.label(),
                "start": f.span.start,
                "end": f.span.end,
                "confidence": format!("{:?}", f.confidence).to_lowercase(),
                "sensitivity": format!("{:?}", f.sensitivity),
            })
        })
        .collect();

    Ok(Json(json!({ "findings": out, "count": out.len() })))
}

/// A 404 body matching the JSON shape of the other endpoints.
pub async fn not_found() -> impl IntoResponse {
    (StatusCode::NOT_FOUND, Json(json!({ "error": "not found" })))
}
