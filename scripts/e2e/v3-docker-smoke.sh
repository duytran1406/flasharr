#!/usr/bin/env bash
# Flasharr v3.0.0 — Multi-Stage Docker Image Build & Runtime Smoke Evaluator
#
# Builds the real production multi-stage Docker image (`flasharr:3.0.0-e2e`),
# records compressed/unpacked image size metrics, boots an isolated ephemeral
# container on a dynamic localhost port with bind-mounted `/appData` and unified
# `/data/{downloads,movies,tv}` volumes, and verifies:
#   1) Container boot, `/api/health` 200 (<15s), and Docker HEALTHCHECK `healthy`
#   2) `gosu` privilege drop to non-root UID:GID 911:911 + `secret.key` mode 600
#   3) Compiled SvelteKit SPA HTML at `/` + bundled `/app/fshare_folder_list.txt` (>6000 lines)
#   4) Full API onboarding, `/data` roots, 6,178-folder catalog import, and disk scan
#      adopting `The Matrix (1999)` with pure-Rust Matroska 2160p HEVC probing
#   5) Graceful `docker stop -t 10` SIGTERM shutdown (ExitCode 0, no SIGKILL timeout)

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "${SCRIPT_DIR}/../.." && pwd)"

VERSION="${VERSION:-3.0.0}"
BUILD_DATE="${BUILD_DATE:-$(date -u +%Y-%m-%dT%H:%M:%SZ)}"
VCS_REF="${VCS_REF:-$(git -C "$REPO_ROOT" rev-parse --short HEAD)}"
IMAGE_TAG="${IMAGE_TAG:-flasharr:3.0.0-e2e}"
CONTAINER_NAME="flasharr-v3-smoke-$$"
REMOVE_IMAGE_ON_EXIT="${REMOVE_IMAGE_ON_EXIT:-0}"
TEMP_DIR=""

log() {
  printf '[v3-docker-smoke] %s\n' "$*"
}

fail() {
  printf '[v3-docker-smoke] FAIL: %s\n' "$*" >&2
  if docker ps -a --format '{{.Names}}' 2>/dev/null | grep -Fxq "$CONTAINER_NAME"; then
    printf '[v3-docker-smoke] --- Container logs (%s) ---\n' "$CONTAINER_NAME" >&2
    docker logs "$CONTAINER_NAME" >&2 || true
    printf '[v3-docker-smoke] --- End container logs ---\n' >&2
  fi
  exit 1
}

cleanup() {
  local exit_code=$?
  set +e

  if docker ps -a --format '{{.Names}}' 2>/dev/null | grep -Fxq "$CONTAINER_NAME"; then
    log "Cleanup: removing container ${CONTAINER_NAME}..."
    docker rm -f "$CONTAINER_NAME" >/dev/null 2>&1 || true
  fi

  if [[ -n "$TEMP_DIR" && -d "$TEMP_DIR" ]]; then
    log "Cleanup: removing ephemeral host volume ${TEMP_DIR}..."
    rm -rf "$TEMP_DIR" 2>/dev/null || {
      # Reclaim UID 911:911 bind-mounted files via ephemeral container before host rm -rf
      docker run --rm -v "${TEMP_DIR}:/cleanup" --entrypoint /bin/sh "$IMAGE_TAG" \
        -c "chown -R $(id -u):$(id -g) /cleanup && rm -rf /cleanup/* /cleanup/.[!.]* 2>/dev/null || true" \
        >/dev/null 2>&1 || true
      rm -rf "$TEMP_DIR" 2>/dev/null || true
    }
  fi

  if [[ "$REMOVE_IMAGE_ON_EXIT" == "1" ]]; then
    log "Cleanup: removing image ${IMAGE_TAG} (REMOVE_IMAGE_ON_EXIT=1)..."
    docker image rm -f "$IMAGE_TAG" >/dev/null 2>&1 || true
  fi

  exit "$exit_code"
}
trap cleanup EXIT

cd "$REPO_ROOT"

# ==============================================================================
# Phase 1: Multi-Stage Docker Build & Image Size Inspection
# ==============================================================================
log "Phase 1/6: Building multi-stage image ${IMAGE_TAG} (VERSION=${VERSION}, VCS_REF=${VCS_REF}, BUILD_DATE=${BUILD_DATE})..."
BUILD_START_EPOCH="$(date +%s)"

DOCKER_BUILDKIT=1 docker build \
  --build-arg VERSION="$VERSION" \
  --build-arg BUILD_DATE="$BUILD_DATE" \
  --build-arg VCS_REF="$VCS_REF" \
  -t "$IMAGE_TAG" \
  .

BUILD_ELAPSED_S="$(( $(date +%s) - BUILD_START_EPOCH ))"

# A new UI release changes the image stamp, never the Rust layer.
DOCKER_BUILDKIT=1 docker build --progress=plain --target backend-builder --output=type=cacheonly \
  --build-arg VCS_REF="${VCS_REF}-ui" --build-arg BUILD_DATE="2000-01-01T00:00:00Z" . 2>&1 |
  awk '/RUN .*cargo build --release/ { step = $1 }
       $1 == step && $2 == "CACHED" { hit = 1 }
       END { exit !hit }' || fail "Changing the image stamp did not reuse the Rust build"
log "PASS [Cache] Rust build cached across image revisions"

IMAGE_INSPECT_JSON="$(docker image inspect "$IMAGE_TAG")"
IMAGE_METRICS="$(
  IMAGE_INSPECT_ENV="$IMAGE_INSPECT_JSON" python3 - "$VERSION" "$VCS_REF" <<'PY'
import json
import os
import sys

expected_version = sys.argv[1]
expected_ref = sys.argv[2]
data = json.loads(os.environ["IMAGE_INSPECT_ENV"])
assert isinstance(data, list) and len(data) == 1, "Expected 1 inspected image"
img = data[0]

size_bytes = int(img.get("Size", 0))
assert size_bytes > 0, f"Expected positive image Size, got {size_bytes}"

labels = (img.get("Config") or {}).get("Labels") or {}
actual_version = labels.get("org.opencontainers.image.version", "")
actual_ref = labels.get("org.opencontainers.image.revision", "")
assert actual_version == expected_version, (
    f"OCI version label mismatch: expected {expected_version!r}, got {actual_version!r}"
)
assert actual_ref == expected_ref, (
    f"OCI revision label mismatch: expected {expected_ref!r}, got {actual_ref!r}"
)

size_mib = size_bytes / (1024 * 1024)
layer_count = len((img.get("RootFS") or {}).get("Layers") or [])
img_id = (img.get("Id") or "")[:19]
print(f"{size_bytes}|{size_mib:.2f} MiB|{layer_count}|{img_id}")
PY
)"

IFS='|' read -r IMAGE_INSPECT_BYTES IMAGE_INSPECT_MIB IMAGE_LAYER_COUNT IMAGE_SHORT_ID <<<"$IMAGE_METRICS"
IMAGE_DISK_USAGE="$(docker images "$IMAGE_TAG" --format '{{.Size}}' | head -n 1)"
log "PASS [Build] Built ${IMAGE_TAG} (${IMAGE_SHORT_ID}) in ${BUILD_ELAPSED_S}s — inspect Size=${IMAGE_INSPECT_MIB} (${IMAGE_INSPECT_BYTES} B), unpacked disk usage=${IMAGE_DISK_USAGE}, layers=${IMAGE_LAYER_COUNT}"

# ==============================================================================
# Phase 2: Ephemeral Host Volumes, Synthetic 2160p HEVC MKV & Container Launch
# ==============================================================================
TEMP_DIR="$(mktemp -d "${TMPDIR:-/tmp}/flasharr-v3-docker-smoke.XXXXXX")"
chmod 755 "$TEMP_DIR"
mkdir -p \
  "${TEMP_DIR}/appData" \
  "${TEMP_DIR}/data/downloads" \
  "${TEMP_DIR}/data/movies/The Matrix (1999)" \
  "${TEMP_DIR}/data/tv"

MATRIX_MKV_HOST="${TEMP_DIR}/data/movies/The Matrix (1999)/The Matrix (1999).mkv"

# Write a real binary-valid Matroska (EBML) container with 3840x2160 HEVC video,
# EAC3 5.1 English audio, and embedded English UTF-8 subtitle track so pure-Rust
# media_probe parses real track metadata during POST /api/library/scan.
python3 - "$MATRIX_MKV_HOST" <<'PY'
import sys

out_path = sys.argv[1]

def vint_size(n: int) -> bytes:
    if n < 0x7F:
        return bytes([0x80 | n])
    if n < 0x3FFF:
        v = 0x4000 | n
        return bytes([(v >> 8) & 0xFF, v & 0xFF])
    if n < 0x1FFFFF:
        v = 0x200000 | n
        return bytes([(v >> 16) & 0xFF, (v >> 8) & 0xFF, v & 0xFF])
    v = 0x10000000 | (n & 0x0FFFFFFF)
    return v.to_bytes(4, "big")

def el(id_bytes: list[int], payload: bytes) -> bytes:
    return bytes(id_bytes) + vint_size(len(payload)) + payload

def uint_el(id_bytes: list[int], val: int) -> bytes:
    if val <= 0xFF:
        b = bytes([val])
    elif val <= 0xFFFF:
        b = val.to_bytes(2, "big")
    else:
        b = val.to_bytes(4, "big")
    return el(id_bytes, b)

ebml_header = el(
    [0x1A, 0x45, 0xDF, 0xA3],
    uint_el([0x42, 0x86], 1) + el([0x42, 0x82], b"matroska"),
)
video_entry = el(
    [0xAE],
    uint_el([0x83], 1)
    + el([0x86], b"V_MPEGH/ISO/HEVC")
    + el(
        [0xE0],
        uint_el([0xB0], 3840)
        + uint_el([0xBA], 2160)
        + el([0x55, 0xB0], uint_el([0x55, 0xBA], 16)),
    ),
)
audio_entry = el(
    [0xAE],
    uint_el([0x83], 2)
    + el([0x86], b"A_EAC3")
    + el([0x22, 0xB5, 0x9C], b"eng")
    + el([0xE1], uint_el([0x9F], 6)),
)
sub_entry = el(
    [0xAE],
    uint_el([0x83], 17)
    + el([0x86], b"S_TEXT/UTF8")
    + el([0x22, 0xB5, 0x9C], b"eng"),
)
tracks = el([0x16, 0x54, 0xAE, 0x6B], video_entry + audio_entry + sub_entry)
cluster_payload = bytes(((i * 31 + 0x5A) & 0xFF) for i in range(32768))
cluster = el([0x1F, 0x43, 0xB6, 0x75], cluster_payload)
segment = el([0x18, 0x53, 0x80, 0x67], tracks + cluster)

with open(out_path, "wb") as f:
    f.write(ebml_header + segment)
PY

chmod -R 777 "${TEMP_DIR}/appData" "${TEMP_DIR}/data"

log "Phase 2/6: Starting container ${CONTAINER_NAME} with default PUID=911:PGID=911 and ephemeral host port (-p 127.0.0.1::8484)..."
BOOT_START_MS="$(python3 -c 'import time; print(int(time.time() * 1000))')"

# Uses image's built-in HEALTHCHECK CMD with a 2s interval so native Docker health
# transitions starting -> healthy well within the 15s boot budget.
docker run -d \
  --name "$CONTAINER_NAME" \
  -p 127.0.0.1::8484 \
  --health-interval=2s \
  --health-timeout=3s \
  --health-start-period=5s \
  --health-retries=5 \
  -v "${TEMP_DIR}/appData:/appData" \
  -v "${TEMP_DIR}/data:/data" \
  -v "${TEMP_DIR}/data/downloads:/separate-mount" \
  "$IMAGE_TAG" >/dev/null

PORT_BINDING="$(docker port "$CONTAINER_NAME" 8484/tcp | head -n 1)"
HOST_PORT="${PORT_BINDING##*:}"
if [[ ! "$HOST_PORT" =~ ^[0-9]+$ ]] || (( HOST_PORT <= 0 )); then
  fail "Failed to resolve ephemeral host port from docker port output: '${PORT_BINDING}'"
fi
BASE_URL="http://127.0.0.1:${HOST_PORT}"
log "Container bound to ${BASE_URL} (container port 8484/tcp)"

# ==============================================================================
# Check 1: Boot & Docker HEALTHCHECK / `/api/health` (within 15s)
# ==============================================================================
log "Phase 3/6 [Check 1/5]: Waiting for ${BASE_URL}/api/health (200) and Docker HEALTHCHECK == healthy (<=15s)..."
HEALTH_DEADLINE_MS="$(( BOOT_START_MS + 15000 ))"
HTTP_HEALTH_OK=0
DOCKER_HEALTH_STATUS="starting"
HEALTH_JSON=""

while true; do
  NOW_MS="$(python3 -c 'import time; print(int(time.time() * 1000))')"
  RUNNING="$(docker inspect --format '{{.State.Running}}' "$CONTAINER_NAME" 2>/dev/null || echo "false")"
  if [[ "$RUNNING" != "true" ]]; then
    fail "Container ${CONTAINER_NAME} exited unexpectedly during startup"
  fi

  if (( HTTP_HEALTH_OK == 0 )); then
    if HEALTH_JSON="$(curl -fsS --max-time 2 "${BASE_URL}/api/health" 2>/dev/null)"; then
      HTTP_HEALTH_OK=1
    fi
  fi

  DOCKER_HEALTH_STATUS="$(docker inspect --format '{{if .State.Health}}{{.State.Health.Status}}{{else}}none{{end}}' "$CONTAINER_NAME")"
  if (( HTTP_HEALTH_OK == 1 )) && [[ "$DOCKER_HEALTH_STATUS" == "healthy" ]]; then
    break
  fi

  if (( NOW_MS >= HEALTH_DEADLINE_MS )); then
    fail "Timed out (>15s) waiting for health (http_ok=${HTTP_HEALTH_OK}, docker_health=${DOCKER_HEALTH_STATUS})"
  fi
  sleep 0.25
done

READY_ELAPSED_MS="$(( $(python3 -c 'import time; print(int(time.time() * 1000))') - BOOT_START_MS ))"

HEALTH_SUMMARY="$(
  HEALTH_ENV="$HEALTH_JSON" python3 - "$VCS_REF" "$BUILD_DATE" <<'PY'
import json
import os
import sys

expected_commit = sys.argv[1]
expected_built_at = sys.argv[2]
payload = json.loads(os.environ["HEALTH_ENV"])
assert payload.get("status") == "ok", f"Expected status='ok', got {payload}"
assert payload.get("commit") == expected_commit, (
    f"Expected commit={expected_commit!r}, got {payload.get('commit')!r}"
)
assert payload.get("built_at") == expected_built_at, (
    f"Expected built_at={expected_built_at!r}, got {payload.get('built_at')!r}"
)
print(f"status={payload['status']}, crate_version={payload.get('version')}, commit={payload['commit']}")
PY
)"
log "PASS [Check 1/5] Container healthy in ${READY_ELAPSED_MS} ms (docker_health=${DOCKER_HEALTH_STATUS}, ${HEALTH_SUMMARY})"

# ==============================================================================
# Check 2: Privilege-Drop Security Check (gosu UID 911 != 0, secret.key mode 600)
# ==============================================================================
log "Phase 4/6 [Check 2/5]: Verifying non-root gosu privilege drop (UID 911) and secret.key mode 600..."
PRIV_INFO="$(
  docker exec "$CONTAINER_NAME" sh -ec '
    FLASHARR_PID=""
    for p in /proc/[0-9]*; do
      pid="${p#/proc/}"
      exe="$(readlink "$p/exe" 2>/dev/null || true)"
      comm="$(cat "$p/comm" 2>/dev/null || true)"
      if [ "$exe" = "/app/flasharr" ] || [ "$comm" = "flasharr" ]; then
        FLASHARR_PID="$pid"
        break
      fi
    done
    if [ -z "$FLASHARR_PID" ]; then
      echo "MISSING_PID"
      exit 1
    fi

    UID_LINE="$(awk "/^Uid:/ {print \$2\":\"\$3\":\"\$4\":\"\$5}" "/proc/${FLASHARR_PID}/status")"
    GID_LINE="$(awk "/^Gid:/ {print \$2\":\"\$3\":\"\$4\":\"\$5}" "/proc/${FLASHARR_PID}/status")"

    SECRET_PATH=""
    if [ -f /appData/secret.key ]; then
      SECRET_PATH="/appData/secret.key"
    elif [ -f /appData/data/secret.key ]; then
      SECRET_PATH="/appData/data/secret.key"
    else
      echo "MISSING_SECRET_KEY"
      exit 1
    fi

    SECRET_STAT="$(stat -c "%a:%u:%g:%s" "$SECRET_PATH")"
    APP_VERSION="$(tr -d "\r\n" < /app/VERSION)"
    printf "%s|%s|%s|%s|%s|%s\n" "$FLASHARR_PID" "$UID_LINE" "$GID_LINE" "$SECRET_PATH" "$SECRET_STAT" "$APP_VERSION"
  '
)"

IFS='|' read -r PROC_PID PROC_UIDS PROC_GIDS SECRET_PATH SECRET_STAT CONTAINER_VERSION_FILE <<<"$PRIV_INFO"

if [[ "$PROC_UIDS" != "911:911:911:911" ]]; then
  fail "Expected /app/flasharr UIDs (real:eff:saved:fs) to be 911:911:911:911 (non-root), got '${PROC_UIDS}'"
fi
if [[ "$PROC_GIDS" != "911:911:911:911" ]]; then
  fail "Expected /app/flasharr GIDs (real:eff:saved:fs) to be 911:911:911:911, got '${PROC_GIDS}'"
fi
if [[ "$SECRET_STAT" != "600:911:911:32" ]]; then
  fail "Expected ${SECRET_PATH} mode:uid:gid:size to be 600:911:911:32, got '${SECRET_STAT}'"
fi
if [[ "$CONTAINER_VERSION_FILE" != "$VERSION" ]]; then
  fail "Expected /app/VERSION='${VERSION}', got '${CONTAINER_VERSION_FILE}'"
fi
log "PASS [Check 2/5] /app/flasharr running as PID ${PROC_PID} with UID=${PROC_UIDS} GID=${PROC_GIDS} (non-root gosu drop confirmed); ${SECRET_PATH} stat=${SECRET_STAT} (mode 600, 32-byte key)"

# ==============================================================================
# Check 3: Static SPA & Bundled Assets Check
# ==============================================================================
log "Phase 5/6 [Check 3/5]: Verifying SvelteKit static SPA at ${BASE_URL}/ and bundled /app/fshare_folder_list.txt..."
SPA_HEADERS="${TEMP_DIR}/spa-headers.txt"
SPA_BODY="${TEMP_DIR}/spa-body.html"
SPA_STATUS="$(curl -fsS -D "$SPA_HEADERS" -o "$SPA_BODY" -w '%{http_code}' "${BASE_URL}/")"
if [[ "$SPA_STATUS" != "200" ]]; then
  fail "Expected GET / to return 200, got ${SPA_STATUS}"
fi
if ! grep -iq '^content-type:.*text/html' "$SPA_HEADERS"; then
  fail "Expected GET / Content-Type text/html, headers: $(cat "$SPA_HEADERS")"
fi
if ! grep -iq '<!doctype html>' "$SPA_BODY" || ! grep -q '_app/immutable/' "$SPA_BODY"; then
  fail "GET / response does not look like compiled SvelteKit SPA bundle"
fi
SPA_BYTES="$(wc -c < "$SPA_BODY" | tr -d ' ')"

BUNDLED_FSHARE_LINES="$(
  docker exec "$CONTAINER_NAME" sh -ec 'test -f /app/fshare_folder_list.txt && wc -l < /app/fshare_folder_list.txt' | tr -d ' \r\n'
)"
if [[ ! "$BUNDLED_FSHARE_LINES" =~ ^[0-9]+$ ]] || (( BUNDLED_FSHARE_LINES <= 6000 )); then
  fail "Expected /app/fshare_folder_list.txt to have > 6000 lines, got '${BUNDLED_FSHARE_LINES}'"
fi
log "PASS [Check 3/5] GET / served compiled SvelteKit SPA (${SPA_BYTES} B HTML, 200 OK); /app/fshare_folder_list.txt has ${BUNDLED_FSHARE_LINES} lines (> 6000)"

# ==============================================================================
# Check 4: In-Container Full API & Hardlink Disk-Scan Workflow
# ==============================================================================
log "Phase 5/6 [Check 4/5]: Running full in-container onboarding, settings, 6,178-folder catalog import & disk scan..."
COOKIE_JAR="${TEMP_DIR}/cookies.txt"
ADMIN_USER="admin"
ADMIN_PASS="flasharr-v3-docker-smoke-password-2026"

# 4.1 Verify setup status == needed
SETUP_STATUS_JSON="$(curl -fsS "${BASE_URL}/api/setup/status")"
python3 -c 'import json,sys; d=json.loads(sys.argv[1]); assert d.get("setup_needed") is True, d' "$SETUP_STATUS_JSON"

# 4.2 Complete POST /api/setup and capture session cookie + generated API key
SETUP_RES_JSON="$(
  curl -fsS -c "$COOKIE_JAR" \
    -X POST "${BASE_URL}/api/setup" \
    -H 'Content-Type: application/json' \
    -d "{\"username\":\"${ADMIN_USER}\",\"password\":\"${ADMIN_PASS}\"}"
)"
API_KEY="$(
  python3 - "$SETUP_RES_JSON" "$ADMIN_USER" <<'PY'
import json
import sys

res = json.loads(sys.argv[1])
expected_user = sys.argv[2]
assert (res.get("user") or {}).get("username") == expected_user, f"Unexpected setup user: {res}"
key = res.get("api_key") or ""
assert len(key) >= 16, f"Expected generated api_key >= 16 chars, got {res}"
print(key)
PY
)"

if ! grep -q 'flasharr_session' "$COOKIE_JAR"; then
  fail "POST /api/setup did not issue flasharr_session cookie"
fi

# Verify header X-Api-Key auth works as well
ACQ_CHECK_JSON="$(curl -fsS -H "X-Api-Key: ${API_KEY}" "${BASE_URL}/api/acquisitions")"
python3 -c 'import json,sys; d=json.loads(sys.argv[1]); assert isinstance(d.get("items"), list), d' "$ACQ_CHECK_JSON"

# 4.3 Configure unified TRaSH /data/downloads, /data/movies, /data/tv roots (hardlink mode)
DL_SETTINGS_JSON="$(
  curl -fsS -b "$COOKIE_JAR" \
    -X PUT "${BASE_URL}/api/settings/downloads" \
    -H 'Content-Type: application/json' \
    -d '{
      "download_root": "/data/downloads",
      "max_concurrent": 3,
      "speed_limit_kib": null,
      "segments_per_file": 4,
      "max_reassign_kib": 512,
      "auto_speed_up": false
    }'
)"
python3 -c 'import json,sys; d=json.loads(sys.argv[1]); assert d.get("download_root") == "/data/downloads", d' "$DL_SETTINGS_JSON"

LIB_SETTINGS_JSON="$(
  curl -fsS -b "$COOKIE_JAR" \
    -X PUT "${BASE_URL}/api/settings/library" \
    -H 'Content-Type: application/json' \
    -d '{
      "movies_root": "/data/movies",
      "series_root": "/data/tv",
      "link_kind": "hardlink",
      "symlink_real_base": null
    }'
)"
python3 -c '
import json, sys
d = json.loads(sys.argv[1])
assert d.get("movies_root") == "/data/movies", d
assert d.get("series_root") == "/data/tv", d
assert d.get("link_kind") == "hardlink", d
' "$LIB_SETTINGS_JSON"

# A second bind of the same directory has the same st_dev but forbids hardlinks.
check_topology() {
  curl -fsS -b "$COOKIE_JAR" "${BASE_URL}/api/system/doctor" | python3 -c '
import json,sys
check = next(c for c in json.load(sys.stdin)["checks"] if c["id"] == "hardlink-topology")
assert check["status"] == sys.argv[1], check
' "$1"
}
check_topology OK
# Library roots persist in the embedded catalog, so vary only the download root.
for root in /separate-mount /data/downloads; do
  curl -fsS -b "$COOKIE_JAR" -X PUT "${BASE_URL}/api/settings/downloads" \
    -H 'Content-Type: application/json' \
    -d "{\"download_root\":\"$root\"}" >/dev/null
  if [[ "$root" == /separate-mount ]]; then check_topology WARN; else check_topology OK; fi
done

# 4.4 Trigger bundled Fshare catalog import inside container (`{"use_bundled_default":true}`)
CATALOG_IMPORT_JSON="$(
  curl -fsS -b "$COOKIE_JAR" \
    -X POST "${BASE_URL}/api/catalog/sources/import" \
    -H 'Content-Type: application/json' \
    -d '{"use_bundled_default":true}'
)"
IMPORTED_FOLDERS="$(
  python3 - "$CATALOG_IMPORT_JSON" <<'PY'
import json
import sys

d = json.loads(sys.argv[1])
added = int(d.get("added", 0))
invalid = int(d.get("invalid", -1))
total = int(d.get("total", 0))
assert added == 6178, f"Expected exactly 6,178 bundled Fshare folders imported, got {d}"
assert invalid == 0, f"Expected 0 invalid bundled Fshare folders, got {d}"
assert total == added, f"Expected total == added ({added}), got {d}"
print(added)
PY
)"

# 4.5 Trigger POST /api/library/scan to adopt `/data/movies/The Matrix (1999)/The Matrix (1999).mkv`
SCAN_JSON="$(
  curl -fsS -b "$COOKIE_JAR" \
    -X POST "${BASE_URL}/api/library/scan" \
    -H 'Content-Type: application/json' \
    -d '{"kind":"all"}'
)"
python3 - "$SCAN_JSON" <<'PY'
import json
import sys

d = json.loads(sys.argv[1])
assert d.get("movies_adopted") == 1, f"Expected movies_adopted=1, got {d}"
assert d.get("files_adopted") == 1, f"Expected files_adopted=1, got {d}"
assert len(d.get("unmatched_files") or []) == 0, f"Expected 0 unmatched_files, got {d}"
PY

# 4.6 Verify GET /api/library/movies returns `The Matrix` (1999) with `has_file: true`
MOVIES_JSON="$(curl -fsS -b "$COOKIE_JAR" "${BASE_URL}/api/library/movies")"
MOVIE_SUMMARY="$(
  python3 - "$MOVIES_JSON" <<'PY'
import json
import sys

d = json.loads(sys.argv[1])
items = d.get("items") or []
assert d.get("total") == 1 and len(items) == 1, f"Expected 1 movie in library, got {d}"
m = items[0]
title = m.get("title") or ""
assert "The Matrix" in title, f"Expected 'The Matrix' in title, got {m}"
assert m.get("year") == 1999, f"Expected year=1999, got {m}"
assert m.get("has_file") is True, f"Expected has_file=True, got {m}"
assert (m.get("size_on_disk") or 0) > 30000, f"Expected positive size_on_disk, got {m}"
print(f"{title} ({m['year']}) [path={m.get('path')}, size={m.get('size_on_disk')} B]")
PY
)"

# Also verify pure-Rust MediaProbe inspected the adopted file inside the container
PROBE_JSON="$(curl -fsS -b "$COOKIE_JAR" "${BASE_URL}/api/subtitles/file/1")"
PROBE_SUMMARY="$(
  python3 - "$PROBE_JSON" <<'PY'
import json
import sys

d = json.loads(sys.argv[1])
probe = d.get("probe") or {}
assert probe.get("container") == "matroska", f"Expected matroska container, got {d}"
v = (probe.get("video_tracks") or [{}])[0]
assert v.get("width") == 3840 and v.get("height") == 2160 and v.get("codec") == "HEVC", (
    f"Expected 3840x2160 HEVC video track, got {v}"
)
subs = probe.get("subtitle_tracks") or []
assert any((s.get("language") or "").lower() in ("en", "eng") for s in subs), (
    f"Expected embedded English subtitle track, got {subs}"
)
print(f"{probe['container']} {v['width']}x{v['height']} {v['codec']} + embedded-eng")
PY
)"

log "PASS [Check 4/5] Full API workflow succeeded: setup+auth OK, /data hardlink roots OK, imported ${IMPORTED_FOLDERS} Fshare folders, adopted ${MOVIE_SUMMARY}, probed ${PROBE_SUMMARY}"

# ==============================================================================
# Check 5: Graceful Container Stop (`docker stop -t 10` without SIGKILL timeout)
# ==============================================================================
log "Phase 6/6 [Check 5/5]: Stopping container gracefully via 'docker stop -t 10 ${CONTAINER_NAME}'..."
STOP_START_MS="$(python3 -c 'import time; print(int(time.time() * 1000))')"
docker stop -t 10 "$CONTAINER_NAME" >/dev/null
STOP_ELAPSED_MS="$(( $(python3 -c 'import time; print(int(time.time() * 1000))') - STOP_START_MS ))"

STOP_STATE="$(docker inspect --format '{{.State.Running}}|{{.State.ExitCode}}|{{.State.OOMKilled}}' "$CONTAINER_NAME")"
IFS='|' read -r AFTER_RUNNING AFTER_EXIT_CODE AFTER_OOM <<<"$STOP_STATE"

if [[ "$AFTER_RUNNING" != "false" ]]; then
  fail "Container is still running after docker stop -t 10"
fi
if [[ "$AFTER_EXIT_CODE" != "0" ]]; then
  fail "Expected graceful SIGTERM ExitCode=0 (not SIGKILL 137 or crash), got ExitCode=${AFTER_EXIT_CODE} after ${STOP_ELAPSED_MS} ms"
fi
if [[ "$AFTER_OOM" != "false" ]]; then
  fail "Container reported OOMKilled=true"
fi
if (( STOP_ELAPSED_MS >= 9000 )); then
  fail "Container stop took ${STOP_ELAPSED_MS} ms (too close to 10s SIGKILL timeout)"
fi

CONTAINER_LOGS="$(docker logs "$CONTAINER_NAME" 2>&1)"
if ! grep -q "shutdown requested" <<<"$CONTAINER_LOGS" || ! grep -q "flasharr stopped" <<<"$CONTAINER_LOGS"; then
  fail "Expected graceful shutdown log markers ('shutdown requested' & 'flasharr stopped') in container logs"
fi

log "PASS [Check 5/5] Graceful SIGTERM stop completed in ${STOP_ELAPSED_MS} ms (ExitCode=${AFTER_EXIT_CODE}, clean shutdown logs verified)"

# Remove the stopped container explicitly here too (trap cleanup EXIT also guards any early failure)
docker rm -f "$CONTAINER_NAME" >/dev/null

printf '\n==============================================================================\n'
printf 'FLASHARR v3.0.0 DOCKER BUILD & RUNTIME SMOKE SUITE — ALL 5 CHECKS PASSED (100%%)\n'
printf '==============================================================================\n'
printf '  Image Tag            : %s (%s)\n' "$IMAGE_TAG" "$IMAGE_SHORT_ID"
printf '  Image Size (inspect) : %s (%s bytes)\n' "$IMAGE_INSPECT_MIB" "$IMAGE_INSPECT_BYTES"
printf '  Image Disk Usage     : %s (%s layers)\n' "$IMAGE_DISK_USAGE" "$IMAGE_LAYER_COUNT"
printf '  Build Duration       : %ss (VERSION=%s, VCS_REF=%s)\n' "$BUILD_ELAPSED_S" "$VERSION" "$VCS_REF"
printf '  Health Ready         : %s ms (Docker HEALTHCHECK=%s)\n' "$READY_ELAPSED_MS" "$DOCKER_HEALTH_STATUS"
printf '  Privilege Drop       : PID %s running as UID=%s GID=%s (gosu non-root)\n' "$PROC_PID" "$PROC_UIDS" "$PROC_GIDS"
printf '  Secret Key Security  : %s (%s)\n' "$SECRET_PATH" "$SECRET_STAT"
printf '  Static SPA & Assets  : GET / -> 200 (%s B HTML), fshare_folder_list.txt=%s lines\n' "$SPA_BYTES" "$BUNDLED_FSHARE_LINES"
printf '  In-Container Workflow: %s Fshare folders imported; %s; MediaProbe=%s\n' "$IMPORTED_FOLDERS" "$MOVIE_SUMMARY" "$PROBE_SUMMARY"
printf '  Graceful SIGTERM Stop: %s ms (ExitCode=%s)\n' "$STOP_ELAPSED_MS" "$AFTER_EXIT_CODE"
printf '==============================================================================\n'
