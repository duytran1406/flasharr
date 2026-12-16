#!/usr/bin/env bash
# Self-test for check-architecture.sh. Builds a small fixture tree in a temporary
# directory, breaks one rule at a time and expects the guard to fail with that rule's
# tag, then to pass again once the offender is removed.
set -euo pipefail

GUARD="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/check-architecture.sh"
FIX="$(mktemp -d)"
trap 'rm -rf "$FIX"' EXIT
export ROOT="$FIX" ALLOW_DIR="$FIX/scripts"
passed=0

lines() { local n=$1 i; for ((i = 0; i < n; i++)); do echo "// line $i"; done; }

expect_pass() {
  local out
  if ! out=$("$GUARD" 2>&1); then
    echo "NOT OK: $1: expected pass, got:"; echo "$out"; exit 1
  fi
  passed=$((passed + 1)); echo "ok: $1"
}

expect_fail() { # description tag
  local out
  if out=$("$GUARD" 2>&1); then
    echo "NOT OK: $1: expected failure [$2], guard passed"; exit 1
  fi
  if ! grep -q "FAIL \[$2\]" <<< "$out"; then
    echo "NOT OK: $1: expected tag [$2], got:"; echo "$out"; exit 1
  fi
  passed=$((passed + 1)); echo "ok: $1"
}

# A clean fixture.
mkdir -p "$FIX/backend/crates/core/src" "$FIX/backend/crates/server/src" \
  "$FIX/backend/crates/providers/src/alpha" "$FIX/backend/crates/providers/src/beta" \
  "$FIX/backend/crates/providers/src/common" "$FIX/frontend/src/lib/api" \
  "$FIX/frontend/src/routes" "$FIX/scripts"
printf '[package]\nname = "core"\n\n[dependencies]\nserde = "1"\n' > "$FIX/backend/crates/core/Cargo.toml"
echo '//! core' > "$FIX/backend/crates/core/src/lib.rs"
echo 'use crate::common::http;' > "$FIX/backend/crates/providers/src/alpha/mod.rs"
echo 'use crate::common::http;' > "$FIX/backend/crates/providers/src/beta/mod.rs"
echo 'pub mod http;' > "$FIX/backend/crates/providers/src/common/mod.rs"
echo 'export const get = (u: string) => fetch(u);' > "$FIX/frontend/src/lib/api/client.ts"
echo '<p>page</p>' > "$FIX/frontend/src/routes/+page.svelte"
expect_pass "clean tree"

# Rule 1: Rust file size.
lines 2001 > "$FIX/backend/crates/server/src/big.rs"
expect_fail "rust file over 2000 lines" rust-size
rm "$FIX/backend/crates/server/src/big.rs"
lines 2001 > "$FIX/backend/crates/server/src/tests.rs"
lines 2001 > "$FIX/backend/crates/server/src/thing_tests.rs"
expect_pass "test files are exempt from the size limit"
rm "$FIX/backend/crates/server/src/tests.rs" "$FIX/backend/crates/server/src/thing_tests.rs"
lines 2000 > "$FIX/backend/crates/server/src/edge.rs"
expect_pass "exactly 2000 lines is allowed"
rm "$FIX/backend/crates/server/src/edge.rs"

# Rule 2: frontend file size and its allowlist.
lines 2001 > "$FIX/frontend/src/routes/Big.svelte"
expect_fail "new frontend file over 2000 lines" frontend-size
echo "2001 frontend/src/routes/Big.svelte" > "$FIX/scripts/frontend-size-allowlist.txt"
expect_pass "allowlisted frontend offender"
lines 2002 > "$FIX/frontend/src/routes/Big.svelte"
expect_fail "allowlisted offender grew" frontend-size
lines 1900 > "$FIX/frontend/src/routes/Big.svelte"
expect_fail "fixed offender still on the allowlist" frontend-size
: > "$FIX/scripts/frontend-size-allowlist.txt"
expect_pass "offender fixed and removed from the allowlist"
rm "$FIX/frontend/src/routes/Big.svelte"
lines 2100 > "$FIX/frontend/src/lib/api/types.gen.ts"
expect_pass "generated .gen.ts files are exempt"
rm "$FIX/frontend/src/lib/api/types.gen.ts"

# Rule 3: forbidden crates in core.
for dep in 'axum = "0.7"' 'reqwest = { version = "0.11" }' 'rusqlite.workspace = true' 'r2d2_sqlite = "0.24"' 'tower-http = "0.5"'; do
  printf '[package]\nname = "core"\n\n[dependencies]\nserde = "1"\n%s\n' "$dep" > "$FIX/backend/crates/core/Cargo.toml"
  expect_fail "core depends on: $dep" core-deps
done
printf '[package]\nname = "core"\n\n[dependencies.axum]\nversion = "0.7"\n' > "$FIX/backend/crates/core/Cargo.toml"
expect_fail "core depends on axum in table form" core-deps
printf '[package]\nname = "core"\n\n[dependencies]\nserde = "1"\n' > "$FIX/backend/crates/core/Cargo.toml"
expect_pass "core dependencies clean again"

# Rule 4: cross-provider imports.
echo 'use crate::beta::client::Thing;' >> "$FIX/backend/crates/providers/src/alpha/mod.rs"
expect_fail "provider imports another provider" provider-import
echo 'use crate::common::http;' > "$FIX/backend/crates/providers/src/alpha/mod.rs"
echo 'use crate::{common::http, beta::Thing};' >> "$FIX/backend/crates/providers/src/alpha/mod.rs"
expect_fail "provider imports another provider in a group import" provider-import
echo 'use crate::common::http;' > "$FIX/backend/crates/providers/src/alpha/mod.rs"
expect_pass "provider imports clean again"

# Rule 5: references to the legacy backend.
echo '// see backend-legacy/src/main.rs' > "$FIX/backend/crates/server/src/note.rs"
expect_fail "path into backend-legacy" legacy-reference
echo 'use backend_legacy::x;' > "$FIX/backend/crates/server/src/note.rs"
expect_fail "import of backend_legacy" legacy-reference
rm "$FIX/backend/crates/server/src/note.rs"
expect_pass "legacy references removed"

# Rule 6: fetch( outside lib/api and its allowlist.
echo 'const r = await fetch("/api/x");' > "$FIX/frontend/src/routes/load.ts"
expect_fail "fetch( outside lib/api" frontend-fetch
echo "1 frontend/src/routes/load.ts" > "$FIX/scripts/frontend-fetch-allowlist.txt"
expect_pass "allowlisted fetch( caller"
echo 'const s = await fetch("/api/y");' >> "$FIX/frontend/src/routes/load.ts"
expect_fail "allowlisted caller gained a fetch(" frontend-fetch
echo 'const r = refetch("/api/x");' > "$FIX/frontend/src/routes/load.ts"
expect_fail "fixed caller still on the allowlist" frontend-fetch
: > "$FIX/scripts/frontend-fetch-allowlist.txt"
expect_pass "refetch( is not fetch(, and the entry is removed"

# Rule 7: hard-deleted subsystems stay deleted.
mkdir -p "$FIX/backend-legacy"
expect_fail "resurrected backend-legacy directory" deleted-subsystem
rmdir "$FIX/backend-legacy"
mkdir -p "$FIX/backend/crates/providers/src/arr"
expect_fail "resurrected providers/src/arr directory" deleted-subsystem
rmdir "$FIX/backend/crates/providers/src/arr"
mkdir -p "$FIX/backend/crates/server/src/emulation"
expect_fail "resurrected server/src/emulation directory" deleted-subsystem
rmdir "$FIX/backend/crates/server/src/emulation"
expect_pass "deleted subsystems absent again"

echo "all $passed guard self-tests passed"
