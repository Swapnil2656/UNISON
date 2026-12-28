FROM rust:1-slim AS builder
WORKDIR /app
COPY Cargo.toml ./
COPY src ./src
RUN cargo build --release

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates && rm -rf /var/lib/apt/lists/*
COPY --from=builder /app/target/release/syncspeaker-relay /usr/local/bin/syncspeaker-relay
ENV PORT=7860
ENV RUST_LOG=info,syncspeaker_relay=info
EXPOSE 7860
CMD ["/usr/local/bin/syncspeaker-relay"]
