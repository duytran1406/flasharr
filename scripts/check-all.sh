#!/usr/bin/env bash
# Runs the checks CI runs, locally, and stops at the first failure.
#
#   scripts/check-all.sh             backend, generated API types, architecture guard
#   scripts/check-all.sh --frontend  the same plus the frontend (check, lint, test, build)
#
# The test run is captured and summarised; on failure the failing tests are shown.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
LOG="$(mktemp)"
trap 'rm -f "$LOG"' EXIT

cd "$ROOT/backend"
cargo fmt --check
if ! cargo clippy --workspace --all-targets -- -D warnings > "$LOG" 2>&1; then
  grep -E "^error" "$LOG" | head -20
  echo "CLIPPY FAILED"
  exit 1
fi
echo "clippy: clean"
if ! cargo test --workspace > "$LOG" 2>&1; then
  grep -E 'FAILED|panicked|error(\[|:)' "$LOG" | head -20
  echo "TESTS FAILED"
  exit 1
fi
grep -E '^test result' "$LOG" | awk '{p+=$4; f+=$6; i+=$8} END {print "rust tests passed", p, "failed", f, "ignored", i}'

cd "$ROOT"
scripts/generate-api-types.sh --check
if ! scripts/check-architecture.sh > "$LOG" 2>&1; then
  grep -E "^FAIL" "$LOG" | head -20
  echo "ARCHITECTURE CHECK FAILED"
  exit 1
fi
tail -1 "$LOG"

if [ "${1:-}" = "--frontend" ]; then
  cd "$ROOT/frontend"
  # `| tail -1` would swallow the exit code, so each step is checked separately.
  for step in check lint build; do
    if ! npm run "$step" > "$LOG" 2>&1; then
      tail -20 "$LOG"
      echo "FRONTEND $step FAILED"
      exit 1
    fi
    echo "frontend $step: ok"
  done
  if ! npm test > "$LOG" 2>&1; then
    grep -E 'FAIL|✕|Error' "$LOG" | head -20
    echo "FRONTEND TESTS FAILED"
    exit 1
  fi
  grep -E 'Test Files|Tests ' "$LOG"
fi
