#!/bin/sh
# Flasharr Final Form Container Entrypoint
# Normalizes ServerConfig environment defaults, bootstraps /appData and unified
# /data media directories, fixes volume ownership, and drops privileges via gosu.

set -eu

PUID="${PUID:-911}"
PGID="${PGID:-911}"
UMASK="${UMASK:-002}"
RUN_AS_ROOT="${FLASHARR_RUN_AS_ROOT:-false}"

# Normalize ServerConfig environment variables (backend/crates/server/src/config.rs).
# Support FLASHARR_DATA_DIR as a fallback alias if FLASHARR_APPDATA_DIR is unset.
if [ -z "${FLASHARR_APPDATA_DIR:-}" ] && [ -n "${FLASHARR_DATA_DIR:-}" ]; then
    FLASHARR_APPDATA_DIR="$FLASHARR_DATA_DIR"
fi
FLASHARR_APPDATA_DIR="${FLASHARR_APPDATA_DIR:-/appData}"
FLASHARR_STATIC_DIR="${FLASHARR_STATIC_DIR:-/app/static}"
FLASHARR_PORT="${FLASHARR_PORT:-8484}"
export FLASHARR_APPDATA_DIR FLASHARR_STATIC_DIR FLASHARR_PORT

umask "$UMASK"

if [ "$(id -u)" = "0" ]; then
    if getent group flasharr >/dev/null 2>&1; then
        groupmod -o -g "$PGID" flasharr 2>/dev/null || true
    fi

    if id flasharr >/dev/null 2>&1; then
        usermod -o -u "$PUID" -g "$PGID" flasharr 2>/dev/null || true
    fi

    mkdir -p \
        "$FLASHARR_APPDATA_DIR/config" \
        "$FLASHARR_APPDATA_DIR/data" \
        "$FLASHARR_APPDATA_DIR/downloads" \
        "$FLASHARR_APPDATA_DIR/logs"
    chown -R "$PUID:$PGID" "$FLASHARR_APPDATA_DIR" 2>/dev/null || true
    chmod -R ug+rwX "$FLASHARR_APPDATA_DIR" 2>/dev/null || true
    if [ -f "$FLASHARR_APPDATA_DIR/secret.key" ]; then
        chmod 600 "$FLASHARR_APPDATA_DIR/secret.key" 2>/dev/null || true
    fi

    # Ensure the unified TRaSH /data hierarchy (/data/downloads, /data/movies, /data/tv)
    # exists and top-level directories are writable without recursively chowning large
    # existing media trees on every container start.
    mkdir -p /data/downloads /data/movies /data/tv 2>/dev/null || true
    for dir in /data /data/downloads /data/movies /data/tv /downloads; do
        if [ -d "$dir" ]; then
            chown "$PUID:$PGID" "$dir" 2>/dev/null || true
            chmod ug+rwX "$dir" 2>/dev/null || true
        fi
    done

    if [ "$RUN_AS_ROOT" = "true" ]; then
        echo "FLASHARR_RUN_AS_ROOT=true set; starting Flasharr as root"
        exec "$@"
    fi

    exec gosu flasharr "$@"
fi

exec "$@"
