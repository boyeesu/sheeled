//! The Sheeled HTTP server.
//!
//! Surfaces:
//! - `POST /beta/litellm_basic_guardrail_api` — the LiteLLM Generic Guardrail
//!   API contract (also usable as a plain guardrail endpoint by any gateway).
//! - `POST /v1/chat/completions` — an OpenAI-compatible proxy that guards the
//!   request, forwards to an upstream, and guards the response.
//! - `GET  /healthz`, `GET /packs` — operational endpoints.

pub mod openai;
pub mod routes;
pub mod state;

pub use state::AppState;

/// Serve the Envoy `ext_proc` gRPC service.
///
/// Runs on its own port so an Envoy sidecar can point at it independently of
/// the HTTP guardrail endpoint.
pub async fn serve_ext_proc(
    addr: std::net::SocketAddr,
    processor: std::sync::Arc<sheeled_extproc::SheeledProcessor>,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    use sheeled_extproc::proto::external_processor_server::ExternalProcessorServer;

    // `AddService` is implemented for shared references, so the Arc can be
    // handed to the server without moving the processor out of it.
    let service = ExternalProcessorServer::from_arc(processor);
    tonic::transport::Server::builder()
        .add_service(service)
        .serve(addr)
        .await?;
    Ok(())
}
