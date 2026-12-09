//! The tonic service implementation.

use crate::proto::{
    external_processor_server::ExternalProcessor, processing_request, processing_response,
    BodyMutation, BodyResponse, CommonResponse, HeadersResponse, HttpStatus, ImmediateResponse,
    ProcessingRequest, ProcessingResponse,
};
use crate::BodyDecision;
use sheeled_core::Jurisdiction;
use sheeled_engine::{Engine, EngineConfig};
use sheeled_policy::{PolicyDecision, PolicyEngine, PolicyInput, RegoPolicyEngine};
use sheeled_redact::{redact, PseudonymMap, RedactMode, RedactionPolicy};
use std::pin::Pin;
use tokio_stream::Stream;
use tonic::{Request, Response, Status};

/// How the processor treats request and response bodies.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GuardScope {
    /// Inspect request bodies and block on a policy decision.
    pub requests: bool,
    /// Inspect response bodies and redact PII out of them.
    ///
    /// Responses are redacted rather than blocked: a model's answer usually
    /// should be delivered with the PII stripped, not discarded.
    pub responses: bool,
}

impl Default for GuardScope {
    fn default() -> Self {
        Self {
            requests: true,
            responses: false,
        }
    }
}

/// The `ExternalProcessor` gRPC service.
pub struct SheeledProcessor {
    engine: Engine,
    policy: RegoPolicyEngine,
    /// Origin jurisdiction for policy evaluation.
    origin: Jurisdiction,
    /// Destination to evaluate transfers against, if configured.
    destination: Option<Jurisdiction>,
    /// Whether a policy block rejects the request or only flags it.
    block_on_policy: bool,
    /// Which bodies to guard.
    scope: GuardScope,
    /// Redaction mode applied to response bodies.
    response_mode: RedactMode,
}

impl SheeledProcessor {
    pub fn new(
        engine: Engine,
        policy: RegoPolicyEngine,
        origin: Jurisdiction,
        destination: Option<Jurisdiction>,
        block_on_policy: bool,
    ) -> Self {
        Self {
            engine,
            policy,
            origin,
            destination,
            block_on_policy,
            scope: GuardScope::default(),
            response_mode: RedactMode::Mask,
        }
    }

    /// Enable or disable response-body guarding, and set the redaction mode.
    pub fn with_response_guarding(mut self, enabled: bool, mode: RedactMode) -> Self {
        self.scope.responses = enabled;
        self.response_mode = mode;
        self
    }

    /// Set which bodies are guarded.
    pub fn with_scope(mut self, scope: GuardScope) -> Self {
        self.scope = scope;
        self
    }

    /// A processor with the default engine and embedded policy.
    pub fn with_defaults(
        origin: Jurisdiction,
        destination: Option<Jurisdiction>,
    ) -> Result<Self, String> {
        let engine = Engine::new(EngineConfig::default());
        let policy = RegoPolicyEngine::embedded().map_err(|e| e.to_string())?;
        Ok(Self::new(engine, policy, origin, destination, true))
    }

    /// Decide what to do with an assembled request body.
    ///
    /// This is the whole guardrail logic, kept separate from the gRPC plumbing
    /// so it can be tested without a network.
    pub fn decide(&self, body: &[u8]) -> BodyDecision {
        let text = String::from_utf8_lossy(body);
        let findings = self.engine.scan(&text);
        if findings.is_empty() {
            return BodyDecision::Continue;
        }

        let mut input = PolicyInput::new(self.origin);
        input.destination_jurisdiction = self.destination;
        input.entities_present = findings
            .iter()
            .map(|f| f.entity.label().to_string())
            .collect();
        input.contains_special_category = findings
            .iter()
            .any(|f| matches!(f.sensitivity, sheeled_core::Sensitivity::SpecialCategory));
        input.redactable = findings
            .iter()
            .map(|f| f.entity.label().to_string())
            .collect();

        match self.policy.evaluate(&input) {
            Ok(PolicyDecision::Block { reason }) if self.block_on_policy => BodyDecision::Block {
                status: 403,
                message: format!("blocked by Sheeled policy: {reason}"),
            },
            _ => BodyDecision::Continue,
        }
    }

    /// Redact PII out of an assembled response body.
    ///
    /// Unlike [`decide`](Self::decide), this never blocks: a response is
    /// rewritten in place. It returns `Replace` only when something was
    /// actually redacted, so a clean response passes through untouched.
    pub fn redact_response(&self, body: &[u8]) -> BodyDecision {
        let text = match std::str::from_utf8(body) {
            Ok(t) => t,
            // A non-UTF-8 body (binary, or a split multibyte sequence) is left
            // alone rather than corrupted by a lossy rewrite.
            Err(_) => return BodyDecision::Continue,
        };
        let findings = self.engine.scan(text);
        if findings.is_empty() {
            return BodyDecision::Continue;
        }

        let mut policy = RedactionPolicy::new();
        for e in sheeled_packs::all_entities() {
            policy.set(e, self.response_mode);
        }
        let mut map = PseudonymMap::new();
        let redacted = redact(text, &findings, &policy, &mut map);
        if redacted == text {
            BodyDecision::Continue
        } else {
            BodyDecision::Replace {
                body: redacted.into_bytes(),
            }
        }
    }

    /// Assemble the responses for one request/response exchange.
    ///
    /// The `Status` error type is fixed by tonic's `ExternalProcessor` trait
    /// signature, so the size of the `Err` variant is not ours to change.
    #[allow(clippy::result_large_err)]
    async fn drive(
        &self,
        mut stream: tonic::Streaming<ProcessingRequest>,
    ) -> Result<Vec<ProcessingResponse>, Status> {
        use futures::StreamExt;

        let mut responses = Vec::new();
        let mut request_buffer: Vec<u8> = Vec::new();
        let mut response_buffer: Vec<u8> = Vec::new();

        while let Some(msg) = stream.next().await {
            let req = msg?;
            if req.observability_mode {
                continue;
            }

            match req.request {
                Some(processing_request::Request::RequestHeaders(_)) => {
                    responses.push(headers_reply(
                        processing_response::Response::RequestHeaders(HeadersResponse {
                            response: Some(continue_common()),
                        }),
                    ));
                }
                Some(processing_request::Request::RequestBody(chunk)) => {
                    request_buffer.extend_from_slice(&chunk.body);
                    if chunk.end_of_stream {
                        match self.decide(&request_buffer) {
                            BodyDecision::Block { status, message } => {
                                responses.push(block_reply(status, message));
                                // The request is rejected; stop reading.
                                break;
                            }
                            BodyDecision::Replace { body } => {
                                responses.push(replace_body_reply(body));
                            }
                            BodyDecision::Continue => {
                                responses.push(body_ok_reply());
                            }
                        }
                    } else {
                        responses.push(body_ok_reply());
                    }
                }
                Some(processing_request::Request::ResponseHeaders(_)) => {
                    responses.push(headers_reply(
                        processing_response::Response::ResponseHeaders(HeadersResponse {
                            response: Some(continue_common()),
                        }),
                    ));
                }
                Some(processing_request::Request::ResponseBody(chunk)) => {
                    if !self.scope.responses {
                        responses.push(response_body_ok_reply());
                        continue;
                    }
                    // Accumulate response chunks so a value split across them is
                    // seen whole, then redact at end of stream.
                    response_buffer.extend_from_slice(&chunk.body);
                    if chunk.end_of_stream {
                        match self.redact_response(&response_buffer) {
                            BodyDecision::Replace { body } => {
                                responses.push(replace_response_body_reply(body));
                            }
                            _ => responses.push(response_body_ok_reply()),
                        }
                    } else {
                        responses.push(response_body_ok_reply());
                    }
                }
                None => {}
            }
        }

        Ok(responses)
    }
}

fn continue_common() -> CommonResponse {
    CommonResponse {
        status: crate::proto::common_response::ResponseStatus::Continue as i32,
        header_mutation: None,
        body_mutation: None,
    }
}

fn headers_reply(resp: processing_response::Response) -> ProcessingResponse {
    ProcessingResponse {
        response: Some(resp),
    }
}

fn body_ok_reply() -> ProcessingResponse {
    ProcessingResponse {
        response: Some(processing_response::Response::RequestBody(BodyResponse {
            response: Some(continue_common()),
        })),
    }
}

fn replace_body_reply(body: Vec<u8>) -> ProcessingResponse {
    ProcessingResponse {
        response: Some(processing_response::Response::RequestBody(BodyResponse {
            response: Some(CommonResponse {
                status: crate::proto::common_response::ResponseStatus::Continue as i32,
                header_mutation: None,
                body_mutation: Some(BodyMutation {
                    mutation: Some(crate::proto::body_mutation::Mutation::Body(body)),
                }),
            }),
        })),
    }
}

fn response_body_ok_reply() -> ProcessingResponse {
    ProcessingResponse {
        response: Some(processing_response::Response::ResponseBody(BodyResponse {
            response: Some(continue_common()),
        })),
    }
}

fn replace_response_body_reply(body: Vec<u8>) -> ProcessingResponse {
    ProcessingResponse {
        response: Some(processing_response::Response::ResponseBody(BodyResponse {
            response: Some(CommonResponse {
                status: crate::proto::common_response::ResponseStatus::Continue as i32,
                header_mutation: None,
                body_mutation: Some(BodyMutation {
                    mutation: Some(crate::proto::body_mutation::Mutation::Body(body)),
                }),
            }),
        })),
    }
}

fn block_reply(status: i32, message: String) -> ProcessingResponse {
    ProcessingResponse {
        response: Some(processing_response::Response::ImmediateResponse(
            ImmediateResponse {
                status: Some(HttpStatus { code: status }),
                headers: None,
                body: message.into_bytes(),
                details: "sheeled_policy_block".to_string(),
            },
        )),
    }
}

#[tonic::async_trait]
impl ExternalProcessor for SheeledProcessor {
    type ProcessStream =
        Pin<Box<dyn Stream<Item = Result<ProcessingResponse, Status>> + Send + 'static>>;

    async fn process(
        &self,
        request: Request<tonic::Streaming<ProcessingRequest>>,
    ) -> Result<Response<Self::ProcessStream>, Status> {
        let responses = self.drive(request.into_inner()).await?;
        let stream = tokio_stream::iter(responses.into_iter().map(Ok));
        Ok(Response::new(Box::pin(stream)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn processor() -> SheeledProcessor {
        SheeledProcessor::with_defaults(Jurisdiction::NG, Some(Jurisdiction::KE)).unwrap()
    }

    #[test]
    fn clean_body_continues() {
        let p = processor();
        assert_eq!(
            p.decide(b"{\"prompt\":\"hello world\"}"),
            BodyDecision::Continue
        );
    }

    #[test]
    fn domestic_body_continues() {
        let p = SheeledProcessor::with_defaults(Jurisdiction::NG, Some(Jurisdiction::NG)).unwrap();
        assert_eq!(
            p.decide(b"Customer NIN 13478900989"),
            BodyDecision::Continue
        );
    }

    #[test]
    fn foreign_transfer_body_blocks() {
        let p = processor();
        match p.decide(b"Customer NIN 13478900989") {
            BodyDecision::Block { status, message } => {
                assert_eq!(status, 403);
                assert!(message.contains("policy"));
            }
            other => panic!("expected a block, got {other:?}"),
        }
    }

    #[test]
    fn clean_response_is_untouched() {
        let p = processor().with_response_guarding(true, RedactMode::Mask);
        assert_eq!(
            p.redact_response(b"{\"content\":\"hello there\"}"),
            BodyDecision::Continue
        );
    }

    #[test]
    fn response_with_pii_is_redacted_not_blocked() {
        let p = processor().with_response_guarding(true, RedactMode::Mask);
        match p.redact_response(b"The customer NIN is 13478900989 on file.") {
            BodyDecision::Replace { body } => {
                let out = String::from_utf8(body).unwrap();
                assert!(out.contains("[NG_NIN]"), "got {out}");
                assert!(!out.contains("13478900989"));
            }
            other => panic!("expected a redaction, got {other:?}"),
        }
    }

    #[test]
    fn response_redaction_uses_the_configured_mode() {
        let p = processor().with_response_guarding(true, RedactMode::Remove);
        match p.redact_response(b"phone +2348021234567") {
            BodyDecision::Replace { body } => {
                let out = String::from_utf8(body).unwrap();
                assert!(!out.contains("8021234567"), "got {out}");
            }
            other => panic!("expected a redaction, got {other:?}"),
        }
    }

    #[test]
    fn non_utf8_response_is_left_alone() {
        let p = processor().with_response_guarding(true, RedactMode::Mask);
        // An invalid UTF-8 sequence must not be lossily rewritten.
        assert_eq!(
            p.redact_response(&[0xff, 0xfe, 0x00]),
            BodyDecision::Continue
        );
    }

    #[test]
    fn response_guarding_is_off_by_default() {
        let p = processor();
        assert!(!p.scope.responses);
        assert!(p.scope.requests);
    }
}
