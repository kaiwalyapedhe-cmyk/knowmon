# Multi-stage Production Dockerfile for Cadence CX (Rust Axum + SQLx + PostgreSQL)
FROM rust:1-bookworm AS builder

WORKDIR /app
RUN apt-get update && apt-get install -y --no-install-recommends \
    pkg-config \
    libssl-dev \
    && rm -rf /var/lib/apt/lists/*

# Cache dependencies first
COPY Cargo.toml Cargo.lock ./
RUN mkdir -p src && echo "fn main() {}" > src/main.rs && cargo build --release && rm -rf src

# Build actual application
COPY src ./src
COPY migrations ./migrations
RUN touch src/main.rs && cargo build --release

# Minimal non-root runtime stage
FROM debian:bookworm-slim AS runtime

RUN apt-get update && apt-get install -y --no-install-recommends \
    ca-certificates \
    libssl3 \
    curl \
    && rm -rf /var/lib/apt/lists/* \
    && groupadd -g 10001 appgroup \
    && useradd -u 10001 -g appgroup -m -s /sbin/nologin appuser

WORKDIR /app
COPY --from=builder /app/target/release/cadence-cx-server /usr/local/bin/cadence-cx-server
COPY --from=builder /app/migrations /app/migrations

# /app/config is a volume in Compose; it inherits this ownership when first created
RUN mkdir -p /app/config && chown -R appuser:appgroup /app && chmod 700 /app/config
USER appuser

ENV APP_ENV=production \
    PORT=8050 \
    STATIC_DIR=/app/static

EXPOSE 8050

HEALTHCHECK --interval=15s --timeout=5s --start-period=10s --retries=3 \
  CMD curl -fsS http://127.0.0.1:8050/api/health/ready || exit 1

ENTRYPOINT ["/usr/local/bin/cadence-cx-server"]
