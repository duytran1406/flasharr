# syntax=docker/dockerfile:1.5
# Multi-stage build for Flasharr

# Build arguments for versioning
ARG VERSION=3.0.0
ARG BUILD_DATE
ARG VCS_REF

# ── Chef stage: install cargo-chef once (cached layer) ──────────────────────
# Pin the builder to bookworm: the runtime stage is debian:12-slim (glibc 2.36).
# A floating rust:slim can move to trixie/glibc 2.38+, producing a binary the
# runtime cannot load (found during M11 staging acceptance, 2026-11-23).
FROM rust:slim-bookworm AS chef
RUN cargo install cargo-chef --locked
RUN apt-get update && apt-get install -y --no-install-recommends \
    libssl-dev \
    pkg-config \
    && rm -rf /var/lib/apt/lists/*
WORKDIR /build

# ── Planner stage: compute the dependency recipe ─────────────────────────────
FROM chef AS planner
COPY backend/ ./
RUN cargo chef prepare --recipe-path recipe.json

# ── Backend builder: cook deps (cached unless Cargo.toml/lock change) ─────────
FROM chef AS backend-builder

# Restore deps from recipe — this layer only re-runs when Cargo.toml/lock change
COPY --from=planner /build/recipe.json recipe.json
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    cargo chef cook --release --recipe-path recipe.json

# Now copy the real workspace and compile the server binary.
# The build stamp is declared here, after the dependency layer, so a new commit
# does not invalidate the cached dependencies. The server's build.rs reads
# VCS_REF and BUILD_DATE and /api/health reports them.
COPY backend/ ./
ARG VERSION
ARG BUILD_DATE
ARG VCS_REF
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,id=flasharr-target-bookworm,target=/build/target \
    VCS_REF="${VCS_REF:-unknown}" BUILD_DATE="${BUILD_DATE:-unknown}" \
    cargo build --release --locked --bin flasharr && \
    cp /build/target/release/flasharr /build/flasharr-binary

# Frontend builder stage
FROM node:22-slim AS frontend-builder

# Install build tools for native modules
RUN apt-get update && apt-get install -y --no-install-recommends \
    g++ \
    make \
    python3 \
    && rm -rf /var/lib/apt/lists/*

WORKDIR /build/frontend

# Shared UI kit, linked from frontend/package.json as "file:../core-ui".
# Its own deps (animejs) must sit in core-ui/node_modules; svelte stays a
# peer so only the frontend's copy is bundled.
COPY core-ui/package.json core-ui/package-lock.json core-ui/.npmrc /build/core-ui/
RUN --mount=type=cache,target=/root/.npm \
    cd /build/core-ui && npm ci --prefer-offline
COPY core-ui/ /build/core-ui/

# Cache dependencies (lockfile resolves native modules for the build platform)
COPY frontend/package.json frontend/package-lock.json ./
RUN --mount=type=cache,target=/root/.npm \
    npm ci --prefer-offline

# Build frontend
COPY frontend/ ./
RUN npm run build

# Final runtime stage
FROM debian:12-slim

# Install runtime dependencies
RUN apt-get update && apt-get install -y --no-install-recommends \
    ca-certificates \
    curl \
    gosu \
    libssl3 \
    && rm -rf /var/lib/apt/lists/*

# Create app user with UID/GID 911 (standard for media stacks)
RUN groupadd -g 911 flasharr && useradd -m -u 911 -g 911 flasharr

WORKDIR /app

# Copy backend binary from build stage
COPY --from=backend-builder /build/flasharr-binary /app/flasharr

# Copy frontend static files
COPY --from=frontend-builder /build/frontend/build /app/static

# Copy bundled Fshare 6,178-folder catalog list for 1-click import inside Docker
COPY fshare_folder_list.txt /app/fshare_folder_list.txt

# Copy entrypoint script
COPY docker-entrypoint.sh /app/docker-entrypoint.sh
RUN chmod +x /app/docker-entrypoint.sh

# Add version metadata (must be before LABEL)
ARG VERSION
ARG BUILD_DATE
ARG VCS_REF

LABEL org.opencontainers.image.title="Flasharr" \
    org.opencontainers.image.description="Self-contained media acquisition, segmented HTTP/BitTorrent downloader, and embedded *arr library suite" \
    org.opencontainers.image.version="${VERSION}" \
    org.opencontainers.image.created="${BUILD_DATE}" \
    org.opencontainers.image.revision="${VCS_REF}" \
    org.opencontainers.image.vendor="Flasharr Team" \
    org.opencontainers.image.licenses="MIT" \
    org.opencontainers.image.url="https://github.com/duytran1406/flasharr" \
    org.opencontainers.image.source="https://github.com/duytran1406/flasharr" \
    org.opencontainers.image.documentation="https://github.com/duytran1406/flasharr/blob/main/README.md"

# Create version files for runtime access (before user switch)
RUN echo "${VERSION}" > /app/VERSION && \
    echo "Build Date: ${BUILD_DATE}" >> /app/BUILD_INFO && \
    echo "Git Commit: ${VCS_REF}" >> /app/BUILD_INFO

# Pre-create persistent /appData and unified TRaSH /data media hierarchy owned by flasharr (911:911)
RUN mkdir -p \
    /appData/config \
    /appData/data \
    /appData/downloads \
    /appData/logs \
    /data/downloads \
    /data/movies \
    /data/tv && \
    chown -R flasharr:flasharr /appData /data /app

# Note: Container starts as root, entrypoint fixes volume permissions
# then drops to flasharr user via gosu

# Set environment variables matching ServerConfig (backend/crates/server/src/config.rs)
ENV FLASHARR_PORT=8484 \
    FLASHARR_APPDATA_DIR=/appData \
    FLASHARR_STATIC_DIR=/app/static \
    FLASHARR_AUTH_MODE=builtin \
    PUID=911 \
    PGID=911 \
    UMASK=002 \
    FLASHARR_RUN_AS_ROOT=false \
    RUST_LOG=info,tower_http=info

# Expose application port
EXPOSE 8484

# Health check - verify the application is responding
HEALTHCHECK --interval=30s --timeout=3s --start-period=10s --retries=3 \
    CMD curl -fsS "http://localhost:${FLASHARR_PORT:-8484}/api/health" || exit 1

# Entrypoint fixes volume permissions then drops to flasharr user
ENTRYPOINT ["/app/docker-entrypoint.sh"]
CMD ["/app/flasharr"]
