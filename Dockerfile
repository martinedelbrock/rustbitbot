# syntax=docker/dockerfile:1

# Builder stage
FROM rust:1.70-slim AS builder
WORKDIR /app

# Install minimal build dependencies
RUN apt-get update && apt-get install -y --no-install-recommends pkg-config libssl-dev ca-certificates && rm -rf /var/lib/apt/lists/*

# Cache deps: create a dummy project layer
COPY Cargo.toml ./
RUN mkdir -p src && echo "fn main(){}" > src/main.rs
RUN cargo build --release && rm -rf src

# Copy actual sources
COPY src ./src

# Build
RUN cargo build --release

# Runtime stage
FROM debian:bullseye-slim AS runtime
WORKDIR /app
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates && rm -rf /var/lib/apt/lists/*
COPY --from=builder /app/target/release/p2p-btc-bot /usr/local/bin/p2p-btc-bot

# Persistent volume for sqlite
VOLUME ["/data"]
ENV DATABASE_URL=sqlite:/data/data.db

# Run as non-root
RUN useradd -m appuser
USER appuser

ENV RUST_LOG=info,sqlx=warn,reqwest=warn
CMD ["/usr/local/bin/p2p-btc-bot"]
