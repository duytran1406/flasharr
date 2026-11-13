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
scripts/check-architecture.sh | tail -1

if [ "${1:-}" = "--frontend" ]; then
  cd "$ROOT/frontend"
  npm run check 2>&1 | tail -1
  npm run lint 2>&1 | tail -1
  npm test 2>&1 | grep -E 'Test Files|Tests '
  npm run build 2>&1 | tail -1
fi
