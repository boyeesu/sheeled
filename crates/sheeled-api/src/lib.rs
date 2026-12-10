//! The LiteLLM Generic Guardrail API surface.
//!
//! This implements the wire contract that LiteLLM's `GenericGuardrailAPI`
//! hook speaks, so any LiteLLM deployment can point at Sheeled with no code
//! changes:
//!
//! - endpoint: `POST {base}/beta/litellm_basic_guardrail_api`
//! - request:  the `GenericGuardrailAPIRequest` shape (see [`types`])
//! - response: `{ "action": "NONE" | "BLOCKED" | "GUARDRAIL_INTERVENED", ... }`
//!
//! The contract was derived from LiteLLM's own type definitions and hook
//! implementation. See `docs/integration/litellm.md`.

pub mod content;
pub mod evaluate;
pub mod types;

pub use evaluate::{GuardrailOutcome, SheeledGuardrail};
pub use types::{GuardrailAction, GuardrailRequest, GuardrailResponse, InputType};
