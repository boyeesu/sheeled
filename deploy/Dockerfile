# Build stage.
FROM rust:1.89-slim AS build
WORKDIR /src
COPY . .
RUN cargo build --release --bin sheeled --bin sheeled-server

# Runtime stage: distroless, non-root, no shell.
FROM gcr.io/distroless/cc-debian12:nonroot
COPY --from=build /src/target/release/sheeled /usr/local/bin/sheeled
COPY --from=build /src/target/release/sheeled-server /usr/local/bin/sheeled-server
USER nonroot
# The guardrail endpoint.
EXPOSE 8081
ENTRYPOINT ["/usr/local/bin/sheeled-server"]
CMD ["--bind", "0.0.0.0:8081"]
