//! The `sheeled-server` binary.

use clap::Parser;
use sheeled_redact::RedactMode;
use sheeled_server::routes;
use sheeled_server::state::{AppState, ServerConfig};
use std::net::SocketAddr;

#[derive(Parser, Debug)]
#[command(name = "sheeled-server", version, about = "Sheeled guardrail server")]
struct Args {
    /// Address to bind.
    #[arg(long, default_value = "127.0.0.1:8081")]
    bind: String,

    /// Upstream base URL for the OpenAI-compatible proxy.
    #[arg(long)]
    upstream: Option<String>,

    /// Environment variable holding the upstream API key.
    #[arg(long, default_value = "OPENAI_API_KEY")]
    upstream_api_key_env: String,

    /// Redaction mode: mask, partial, remove, report, tokenize.
    #[arg(long, default_value = "mask")]
    mode: String,

    /// Enforcement: block, redact, observe.
    #[arg(long, default_value = "block")]
    enforcement: String,

    /// Also serve the Envoy ext_proc gRPC service on this address.
    #[arg(long)]
    ext_proc_bind: Option<String>,

    /// With --ext-proc-bind, also scan and redact response bodies.
    #[arg(long, default_value_t = false)]
    ext_proc_guard_responses: bool,
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "sheeled_server=info".into()),
        )
        .init();

    let args = Args::parse();

    let config = ServerConfig {
        jurisdictions: Vec::new(),
        upstream_base_url: args.upstream.clone(),
        upstream_api_key_env: args.upstream_api_key_env.clone(),
        mode: parse_mode(&args.mode)?,
        enforcement: parse_enforcement(&args.enforcement)?,
    };

    // `--enforcement redact --mode report` cannot do what it says. Report mode
    // leaves text in place by design (it detects and reports without rewriting),
    // so the operator would be told redaction is on while every payload keeps
    // its personal data. Refuse to start rather than run a deployment whose
    // configuration and behaviour disagree.
    if config.enforcement == sheeled_api::Enforcement::Redact
        && config.mode == sheeled_redact::RedactMode::Report
    {
        return Err(
            "--enforcement redact with --mode report is contradictory: report mode never \
             rewrites, so nothing would be redacted. Use --mode mask|partial|remove|tokenize \
             to redact, or --enforcement observe to detect without changing traffic."
                .into(),
        );
    }

    let state = AppState::new(config)?;

    let app = routes::router(state);

    let addr: SocketAddr = args.bind.parse()?;
    tracing::info!("sheeled-server listening on {addr}");
    if args.upstream.is_none() {
        tracing::info!("no --upstream set; the /v1/chat/completions proxy is disabled");
    }

    // Optionally start the Envoy ext_proc gRPC service alongside HTTP.
    if let Some(ext_addr) = &args.ext_proc_bind {
        let ext_addr: SocketAddr = ext_addr.parse()?;
        let processor = sheeled_extproc::SheeledProcessor::with_defaults()
            .map_err(|e| format!("ext_proc setup failed: {e}"))?
            .with_response_guarding(args.ext_proc_guard_responses, parse_mode(&args.mode)?);
        let processor = std::sync::Arc::new(processor);
        tracing::info!("ext_proc gRPC service listening on {ext_addr}");
        if args.ext_proc_guard_responses {
            tracing::info!("ext_proc is also guarding response bodies (redacting PII)");
        }
        tokio::spawn(async move {
            if let Err(e) = sheeled_server::serve_ext_proc(ext_addr, processor).await {
                tracing::error!("ext_proc server failed: {e}");
            }
        });
    }

    let listener = tokio::net::TcpListener::bind(addr).await?;
    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await?;
    Ok(())
}

fn parse_mode(s: &str) -> Result<RedactMode, String> {
    use RedactMode::*;
    match s.to_ascii_lowercase().as_str() {
        "mask" => Ok(Mask),
        "partial" => Ok(Partial),
        "remove" => Ok(Remove),
        "report" => Ok(Report),
        "tokenize" => Ok(Tokenize),
        other => Err(format!("unknown redaction mode: {other}")),
    }
}

fn parse_enforcement(s: &str) -> Result<sheeled_api::evaluate::Enforcement, String> {
    use sheeled_api::evaluate::Enforcement::*;
    match s.to_ascii_lowercase().as_str() {
        "block" => Ok(Block),
        "redact" => Ok(Redact),
        "observe" => Ok(Observe),
        other => Err(format!("unknown enforcement mode: {other}")),
    }
}

async fn shutdown_signal() {
    let _ = tokio::signal::ctrl_c().await;
    tracing::info!("shutting down");
}
