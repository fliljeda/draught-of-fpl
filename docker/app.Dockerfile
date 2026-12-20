# Multi-stage Dockerfile for Draught of FPL
# Stage 1: Builder Dependencies
FROM rust:1.92-trixie AS deps

WORKDIR /build

# Stage 2: Builder
FROM deps AS builder

# Copy manifest files
COPY Cargo.toml Cargo.lock* ./

# Copy source code
COPY src ./src
COPY www ./www

# Build in release mode with cache mounts
# This caches the target directory and cargo registry between builds
RUN --mount=type=cache,target=/build/target \
    cargo build --release && \
    cp /build/target/release/draught-of-fpl /draught-of-fpl

# Stage 3: Runtime
FROM debian:trixie-slim

WORKDIR /app

# Root certificates for HTTPS calls to the FPL API (reqwest uses the system store)
RUN apt-get update && apt-get install -y --no-install-recommends \
    ca-certificates \
    && rm -rf /var/lib/apt/lists/*

# Create non-root user
RUN useradd -m -u 1000 appuser

# Copy binary from builder
COPY --from=builder --chown=appuser:appuser /draught-of-fpl /app/draught-of-fpl
COPY --from=builder --chown=appuser:appuser /build/www /app/www

# Folder for saved finished gameweeks. Docker copies its owner into a new named volume
# mounted here, so appuser can write to the volume.
RUN mkdir /app/cache && chown appuser:appuser /app/cache

# Switch to non-root user
USER appuser

# Set environment variables with defaults
# These can be overridden at runtime
ENV DOF_LEAGUE_ID=26952
ENV DOF_LOCAL_FETCH=false
ENV DOF_LOCAL_URL=
ENV DOF_ASSET_PATH=/app/www/vue
ENV DOF_SERVER_PORT=80
ENV DOF_CACHE_PATH=/app/cache

# Run the application
ENTRYPOINT ["/app/draught-of-fpl"]
