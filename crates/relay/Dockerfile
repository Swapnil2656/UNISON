FROM rust:1.85-slim AS builder
WORKDIR /app
COPY Cargo.toml Cargo.lock ./
COPY crates/relay ./crates/relay
COPY crates/network ./crates/network
COPY crates/protocol ./crates/protocol
RUN cargo build --release -p syncspeaker-relay

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y ca-certificates && rm -rf /var/lib/apt/lists/*
COPY --from=builder /app/target/release/syncspeaker-relay /usr/local/bin/syncspeaker-relay
ENV PORT=8080
EXPOSE 8080
CMD ["syncspeaker-relay"]
