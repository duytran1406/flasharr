#!/usr/bin/env bash
# Flasharr v3.0.0 — Unified End-to-End Verification Orchestrator
#
# Usage:
#   scripts/run-e2e-suite.sh [--fast]       Run Node live-binary E2E suites (default)
#   scripts/run-e2e-suite.sh --playwright   Run headless Chromium Playwright E2E suite
#   scripts/run-e2e-suite.sh --docker       Run multi-stage Docker build & runtime smoke suite
#   scripts/run-e2e-suite.sh --all          Run --fast, --playwright, and --docker sequentially
#   scripts/run-e2e-suite.sh --help         Show usage and environment variable overrides

set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"

usage() {
  cat <<'EOF'
Flasharr v3.0.0 — Unified End-to-End Test Orchestrator

Usage:
  scripts/run-e2e-suite.sh [OPTIONS]

Modes:
  --fast          Run all Node 22 live-binary E2E suites sequentially (default when no args given):
                    1. scripts/e2e/v3-smoke-test.mjs
                    2. scripts/e2e/final-form-e2e.mjs
                    3. scripts/e2e/v3-api-evaluation.mjs
                    4. scripts/e2e/v3-chaos-fault-test.mjs      (auto-detected if present)
                    5. scripts/e2e/v3-bittorrent-swarm-test.mjs (auto-detected if present)
  --playwright    Ensure FLASHARR_BIN + frontend/build exist and run Playwright Chromium E2E:
                    (cd frontend && npm run test:e2e)
  --docker        Run multi-stage OCI build, gosu UID 911 check & runtime container smoke:
                    bash scripts/e2e/v3-docker-smoke.sh
  --all           Run --fast, then --playwright, then --docker sequentially with full breakdown
  -h, --help      Print this help message and exit

Environment Overrides:
  FLASHARR_BIN         Path to prebuilt flasharr server binary. If unset, checks:
                         1) $ROOT/backend/target/debug/flasharr
                         2) $ROOT/backend/target/release/flasharr
                       else builds via cargo build --manifest-path backend/Cargo.toml --bin flasharr.
  FLASHARR_STATIC_DIR  Path to compiled SvelteKit static bundle directory (containing index.html).
                       Defaults to $ROOT/frontend/build (building core-ui + frontend if missing).
EOF
}

RUN_FAST=0
RUN_PLAYWRIGHT=0
RUN_DOCKER=0

if [[ $# -eq 0 ]]; then
  RUN_FAST=1
else
  while [[ $# -gt 0 ]]; do
    case "$1" in
      --fast)
        RUN_FAST=1
        shift
        ;;
      --playwright)
        RUN_PLAYWRIGHT=1
        shift
        ;;
      --docker)
        RUN_DOCKER=1
        shift
        ;;
      --all)
        RUN_FAST=1
        RUN_PLAYWRIGHT=1
        RUN_DOCKER=1
        shift
        ;;
      -h|--help)
        usage
        exit 0
        ;;
      *)
        printf '[run-e2e-suite] ERROR: Unknown option: %s\n\n' "$1" >&2
        usage >&2
        exit 2
        ;;
    esac
  done
fi

log() {
  printf '[run-e2e-suite] %s\n' "$*"
}

die() {
  printf '[run-e2e-suite] ERROR: %s\n' "$*" >&2
  exit 1
}

now_ms() {
  if command -v node >/dev/null 2>&1; then
    node -e 'process.stdout.write(String(Date.now()))'
  elif command -v python3 >/dev/null 2>&1; then
    python3 -c 'import time; print(int(time.time() * 1000), end="")'
  else
    printf '%s' "$(( $(date +%s) * 1000 ))"
  fi
}

format_ms() {
  awk -v ms="$1" 'BEGIN { printf "%.2fs (%d ms)", ms / 1000.0, ms }'
}

BIN_RESOLVED=0
STATIC_RESOLVED=0

ensure_flasharr_bin() {
  if [[ "$BIN_RESOLVED" -eq 1 ]]; then
    return 0
  fi

  if [[ -n "${FLASHARR_BIN:-}" ]]; then
    if [[ ! -f "$FLASHARR_BIN" ]]; then
      die "Pre-set FLASHARR_BIN does not exist: ${FLASHARR_BIN}"
    fi
    if [[ ! -x "$FLASHARR_BIN" ]]; then
      die "Pre-set FLASHARR_BIN is not executable: ${FLASHARR_BIN}"
    fi
    FLASHARR_BIN="$(cd "$(dirname "$FLASHARR_BIN")" && printf '%s/%s' "$(pwd)" "$(basename "$FLASHARR_BIN")")"
    log "Using pre-set FLASHARR_BIN=${FLASHARR_BIN}"
  elif [[ -x "${ROOT}/backend/target/debug/flasharr" ]]; then
    FLASHARR_BIN="${ROOT}/backend/target/debug/flasharr"
    log "Resolved existing debug binary FLASHARR_BIN=${FLASHARR_BIN}"
  elif [[ -x "${ROOT}/backend/target/release/flasharr" ]]; then
    FLASHARR_BIN="${ROOT}/backend/target/release/flasharr"
    log "Resolved existing release binary FLASHARR_BIN=${FLASHARR_BIN}"
  else
    log "No prebuilt flasharr binary found; building via cargo build --manifest-path backend/Cargo.toml --bin flasharr ..."
    cargo build --manifest-path "${ROOT}/backend/Cargo.toml" --bin flasharr
    FLASHARR_BIN="${ROOT}/backend/target/debug/flasharr"
    [[ -x "$FLASHARR_BIN" ]] || die "Expected compiled binary at ${FLASHARR_BIN}"
    log "Compiled FLASHARR_BIN=${FLASHARR_BIN}"
  fi

  export FLASHARR_BIN
  BIN_RESOLVED=1
}

build_frontend_bundle() {
  if [[ ! -d "${ROOT}/core-ui/node_modules" ]]; then
    log "Installing core-ui dependencies (npm ci)..."
    (cd "${ROOT}/core-ui" && npm ci)
  fi
  (cd "${ROOT}/core-ui" && npm run build --if-present)

  if [[ ! -d "${ROOT}/frontend/node_modules" ]]; then
    log "Installing frontend dependencies (npm ci)..."
    (cd "${ROOT}/frontend" && npm ci)
  fi
  log "Building SvelteKit static SPA bundle (frontend/build)..."
  (cd "${ROOT}/frontend" && npm run build)
}

ensure_static_dir() {
  if [[ "$STATIC_RESOLVED" -eq 1 ]]; then
    return 0
  fi

  if [[ -n "${FLASHARR_STATIC_DIR:-}" ]]; then
    if [[ ! -d "$FLASHARR_STATIC_DIR" ]]; then
      die "Pre-set FLASHARR_STATIC_DIR directory does not exist: ${FLASHARR_STATIC_DIR}"
    fi
    FLASHARR_STATIC_DIR="$(cd "$FLASHARR_STATIC_DIR" && pwd)"
    if [[ ! -f "${FLASHARR_STATIC_DIR}/index.html" ]]; then
      die "Pre-set FLASHARR_STATIC_DIR is missing index.html: ${FLASHARR_STATIC_DIR}"
    fi
    log "Using pre-set FLASHARR_STATIC_DIR=${FLASHARR_STATIC_DIR}"
  else
    FLASHARR_STATIC_DIR="${ROOT}/frontend/build"
    if [[ ! -f "${FLASHARR_STATIC_DIR}/index.html" ]]; then
      log "Static SPA index.html missing at ${FLASHARR_STATIC_DIR}; building core-ui + frontend..."
      build_frontend_bundle
    fi
    [[ -f "${FLASHARR_STATIC_DIR}/index.html" ]] || die "Expected ${FLASHARR_STATIC_DIR}/index.html after frontend build"
    log "Resolved FLASHARR_STATIC_DIR=${FLASHARR_STATIC_DIR}"
  fi

  export FLASHARR_STATIC_DIR
  STATIC_RESOLVED=1
}

ensure_playwright_prereqs() {
  ensure_flasharr_bin

  if [[ ! -d "${ROOT}/core-ui/node_modules" ]]; then
    log "Installing core-ui dependencies (npm ci)..."
    (cd "${ROOT}/core-ui" && npm ci)
  fi
  if [[ ! -d "${ROOT}/frontend/node_modules" ]]; then
    log "Installing frontend dependencies (npm ci)..."
    (cd "${ROOT}/frontend" && npm ci)
  fi
  if [[ ! -f "${ROOT}/frontend/build/index.html" ]]; then
    log "Building frontend/build for Playwright E2E suite..."
    (cd "${ROOT}/frontend" && npm run build)
  fi
  if [[ -z "${FLASHARR_STATIC_DIR:-}" ]]; then
    export FLASHARR_STATIC_DIR="${ROOT}/frontend/build"
    STATIC_RESOLVED=1
  fi
}

declare -a SUMMARY_NAMES=()
declare -a SUMMARY_MODES=()
declare -a SUMMARY_STATUSES=()
declare -a SUMMARY_DURATIONS=()

PASS_COUNT=0
FAIL_COUNT=0
SKIP_COUNT=0

record_result() {
  local name="$1"
  local mode="$2"
  local status="$3"
  local duration="$4"

  SUMMARY_NAMES+=("$name")
  SUMMARY_MODES+=("$mode")
  SUMMARY_STATUSES+=("$status")
  SUMMARY_DURATIONS+=("$duration")

  case "$status" in
    PASS) PASS_COUNT=$(( PASS_COUNT + 1 )) ;;
    FAIL) FAIL_COUNT=$(( FAIL_COUNT + 1 )) ;;
    SKIP) SKIP_COUNT=$(( SKIP_COUNT + 1 )) ;;
  esac
}

run_timed_suite() {
  local label="$1"
  local mode="$2"
  shift 2

  printf '\n================================================================================\n'
  log "START [${mode}] ${label}"
  printf '================================================================================\n'

  local start_ms end_ms elapsed_ms formatted_elapsed
  start_ms="$(now_ms)"

  if "$@"; then
    end_ms="$(now_ms)"
    elapsed_ms=$(( end_ms - start_ms ))
    formatted_elapsed="$(format_ms "$elapsed_ms")"
    log "PASS [${mode}] ${label} — ${formatted_elapsed}"
    record_result "$label" "$mode" "PASS" "$formatted_elapsed"
  else
    local rc=$?
    end_ms="$(now_ms)"
    elapsed_ms=$(( end_ms - start_ms ))
    formatted_elapsed="$(format_ms "$elapsed_ms")"
    log "FAIL [${mode}] ${label} (exit code ${rc}) — ${formatted_elapsed}"
    record_result "$label" "$mode" "FAIL" "${formatted_elapsed} [exit ${rc}]"
  fi
}

run_node_suite() {
  local rel_path="$1"
  local optional="${2:-0}"
  local abs_path="${ROOT}/${rel_path}"

  if [[ ! -f "$abs_path" ]]; then
    if [[ "$optional" == "1" ]]; then
      log "SKIP [fast] ${rel_path} — file not present on disk yet (not yet merged)"
      record_result "$rel_path" "fast" "SKIP" "0.00s (not yet merged)"
      return 0
    fi
    log "FAIL [fast] Required suite missing on disk: ${rel_path}"
    record_result "$rel_path" "fast" "FAIL" "0.00s [missing file]"
    return 0
  fi

  run_timed_suite "$rel_path" "fast" node "$abs_path"
}

run_playwright_cmd() {
  (cd "${ROOT}/frontend" && npm run test:e2e)
}

run_docker_cmd() {
  bash "${ROOT}/scripts/e2e/v3-docker-smoke.sh"
}

TOTAL_START_MS="$(now_ms)"

if [[ "$RUN_FAST" -eq 1 ]]; then
  ensure_flasharr_bin
  ensure_static_dir

  # Required live-binary Node E2E suites
  run_node_suite "scripts/e2e/v3-smoke-test.mjs" 0
  run_node_suite "scripts/e2e/final-form-e2e.mjs" 0
  run_node_suite "scripts/e2e/v3-api-evaluation.mjs" 0

  # Auto-detected Phase 2 live-binary suites (run when merged, skip gracefully otherwise)
  run_node_suite "scripts/e2e/v3-chaos-fault-test.mjs" 1
  run_node_suite "scripts/e2e/v3-bittorrent-swarm-test.mjs" 1
fi

if [[ "$RUN_PLAYWRIGHT" -eq 1 ]]; then
  ensure_playwright_prereqs
  run_timed_suite "frontend (npm run test:e2e)" "playwright" run_playwright_cmd
fi

if [[ "$RUN_DOCKER" -eq 1 ]]; then
  if [[ ! -f "${ROOT}/scripts/e2e/v3-docker-smoke.sh" ]]; then
    log "FAIL [docker] Required suite missing: scripts/e2e/v3-docker-smoke.sh"
    record_result "scripts/e2e/v3-docker-smoke.sh" "docker" "FAIL" "0.00s [missing file]"
  else
    run_timed_suite "scripts/e2e/v3-docker-smoke.sh" "docker" run_docker_cmd
  fi
fi

TOTAL_END_MS="$(now_ms)"
TOTAL_ELAPSED_MS=$(( TOTAL_END_MS - TOTAL_START_MS ))
TOTAL_FORMATTED="$(format_ms "$TOTAL_ELAPSED_MS")"

printf '\n========================================================================================\n'
printf 'FLASHARR v3.0.0 UNIFIED E2E SUMMARY\n'
printf '========================================================================================\n'
printf '%-46s %-12s %-8s %s\n' "Suite" "Mode" "Status" "Duration"
printf -- '----------------------------------------------------------------------------------------\n'

for i in "${!SUMMARY_NAMES[@]}"; do
  printf '%-46s %-12s %-8s %s\n' \
    "${SUMMARY_NAMES[$i]}" \
    "${SUMMARY_MODES[$i]}" \
    "${SUMMARY_STATUSES[$i]}" \
    "${SUMMARY_DURATIONS[$i]}"
done

printf -- '----------------------------------------------------------------------------------------\n'
printf 'Result Breakdown : %d passed, %d failed, %d skipped (%d total)\n' \
  "$PASS_COUNT" "$FAIL_COUNT" "$SKIP_COUNT" "${#SUMMARY_NAMES[@]}"
printf 'Total Wall Time  : %s\n' "$TOTAL_FORMATTED"
if [[ -n "${FLASHARR_BIN:-}" ]]; then
  printf 'Binary Tested    : %s\n' "$FLASHARR_BIN"
fi
if [[ -n "${FLASHARR_STATIC_DIR:-}" ]]; then
  printf 'Static Bundle    : %s\n' "$FLASHARR_STATIC_DIR"
fi
printf '========================================================================================\n'

if [[ "$FAIL_COUNT" -gt 0 ]]; then
  exit 1
fi
exit 0
