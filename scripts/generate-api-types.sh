#!/usr/bin/env bash
# Regenerates the TypeScript types of the API in frontend/src/lib/api/generated/
# from the Rust DTOs (adr/0004). ts-rs writes them while the server's tests run;
# the output folder is set in backend/.cargo/config.toml.
#
#   scripts/generate-api-types.sh          regenerate
#   scripts/generate-api-types.sh --check  fail if the committed files are stale
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
OUT="frontend/src/lib/api/generated"

rm -rf "${ROOT:?}/$OUT"
(cd "$ROOT/backend" && cargo test --quiet -p flasharr-server export_bindings >/dev/null)

if [ "${1:-}" = "--check" ]; then
  # Differences from what git holds (committed or staged), and files git does not know.
  changes=$(git -C "$ROOT" diff --name-status -- "$OUT"; git -C "$ROOT" ls-files --others --exclude-standard -- "$OUT")
  if [ -n "$changes" ]; then
    echo "API types are stale. Run scripts/generate-api-types.sh and commit the result:"
    echo "$changes"
    exit 1
  fi
  echo "API types are up to date."
else
  echo "Wrote $(find "$ROOT/$OUT" -name '*.ts' | wc -l) files to $OUT"
fi
