//! The Envoy `ext_proc` external processing service.
//!
//! This is the Kubernetes-native, language-agnostic integration surface. It runs
//! as a sidecar next to an Envoy-based gateway (including the Envoy AI Gateway,
//! now called Agent Router) and inspects the request body before it reaches the
//! upstream model.
//!
//! Protocol summary (see `proto` for the message subset):
//!
//! 1. The data plane opens a bidirectional gRPC stream and sends
//!    `request_headers`, then `request_body` chunks.
//! 2. Sheeled buffers the request body until `end_of_stream`.
//! 3. It scans the assembled body. On a policy block it answers with an
//!    `ImmediateResponse`; otherwise it replies `Continue` for each message.
//!
//! The request path is guarded. Response guarding is planned; the protocol
//! supports it via the same `response_body` messages.

/// The generated ext_proc types and service.
///
/// Generated from `proto/ext_proc.proto` by `build.rs`, using a vendored
/// `protoc` so no system protobuf install is required.
pub mod proto {
    #![allow(clippy::all)]
    tonic::include_proto!("sheeled.ext_proc.v3");
}

mod service;

pub use service::{GuardScope, SheeledProcessor};

/// The guardrail action Sheeled takes on a body.
#[derive(Clone, Debug, PartialEq)]
pub enum BodyDecision {
    /// Let the body through unchanged.
    Continue,
    /// Reject with the given HTTP status and message.
    Block { status: i32, message: String },
    /// Replace the body (used for redaction).
    Replace { body: Vec<u8> },
}
