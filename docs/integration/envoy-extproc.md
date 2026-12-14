# Integrating with Envoy (ext_proc)

Sheeled implements Envoy's **external processing** (`ext_proc`) protocol, so it
can guard traffic on any Envoy-fronted gateway — including the Envoy AI Gateway,
now called Agent Router. It runs as a gRPC sidecar.

## 1. Run Sheeled with the ext_proc service

```sh
sheeled-server \
  --bind 0.0.0.0:8081 \
  --ext-proc-bind 0.0.0.0:8083 \
  --ext-proc-guard-responses
```

The HTTP guardrail endpoint and the gRPC ext_proc service run side by side.
`--ext-proc-guard-responses` is optional and adds response-body guarding (see
below); without it, response bodies are passed through untouched.

## 2. Point Envoy at it

An `EnvoyExtensionPolicy` (Envoy Gateway) or an `ext_proc` HTTP filter
configuration references the service:

```yaml
apiVersion: gateway.envoyproxy.io/v1alpha1
kind: EnvoyExtensionPolicy
metadata:
  name: sheeled-guard
spec:
  targetRefs:
    - group: gateway.networking.k8s.io
      kind: HTTPRoute
      name: ai-route
  extProc:
    - backendRefs:
        - name: sheeled-sheeled
          port: 8083
      processingMode:
        request:
          body: Buffered
        response:
          body: Buffered
```

`Buffered` request-body mode is required: Sheeled needs the whole body before it
can decide, because a PII entity or an account number can be split across
chunks. If you enable response guarding, use `Buffered` for responses too, so a
value split across chunks is seen whole before it is rewritten.

## Protocol flow

1. Envoy opens a bidirectional gRPC stream and sends `request_headers`, then
   `request_body` chunks.
2. Sheeled buffers the body until `end_of_stream`.
3. It scans the buffered body. On a block it answers with an
   `ImmediateResponse` (HTTP 403); otherwise it replies `Continue`.
4. If response guarding is enabled, Sheeled buffers `response_body` chunks the
   same way and, at `end_of_stream`, redacts PII out of the body. Responses are
   **never blocked** — a model's answer is delivered with the PII stripped, not
   discarded.

## What is and is not guarded

- **Request bodies: guarded.** This is where a prompt carrying a national ID, an
  account number or a live credential is stopped.
- **Response bodies: guarded when `--ext-proc-guard-responses` is set.** They
  are redacted (masked, or removed, following `--mode`), never blocked. This
  catches a model that echoes PII back, or emits data it should not. A
  non-UTF-8 response body is passed through untouched rather than corrupted by a
  lossy rewrite.

## Design notes

- Sheeled's proto (`crates/sheeled-extproc/proto/ext_proc.proto`) is a
  self-contained subset of Envoy's, so the build needs no system `protoc`
  (it uses a vendored one) and no Envoy proto tree.
- Because Sheeled buffers, memory is proportional to the largest request body.
  Bound it at the gateway with `max_request_bytes`, or set Sheeled to stream in
  a future version.
