#!/usr/bin/env bash
# Architecture guard rails. Rules: docs/refactor/ARCHITECTURE.md sections 2 and 13.
#
#   scripts/check-architecture.sh                    check, exit 1 on any failure
#   scripts/check-architecture.sh --write-allowlists rewrite the two frontend allowlists
#                                                    from the current tree
#
# The allowlists hold today's frontend offenders with their current counts. A listed
# file may shrink but not grow, and must be removed from the list once it complies,
# so the lists can only get shorter. Use --write-allowlists only to create the lists
# or after fixing offenders, never to admit a new one.
#
# The 400-line function limit is not checked here: clippy's too_many_lines does it
# (backend/clippy.toml).
#
# ROOT and ALLOW_DIR can be overridden; the self-test does that.
set -euo pipefail

ROOT="${ROOT:-$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)}"
ALLOW_DIR="${ALLOW_DIR:-$ROOT/scripts}"
SIZE_ALLOW="$ALLOW_DIR/frontend-size-allowlist.txt"
FETCH_ALLOW="$ALLOW_DIR/frontend-fetch-allowlist.txt"
MAX_LINES=2000
MAX_RUST_LINES=4000
FORBIDDEN_CORE_DEPS='axum|reqwest|rusqlite|r2d2|tower'

failures=0
warnings=0
fail() { printf 'FAIL [%s] %s\n' "$1" "$2"; failures=$((failures + 1)); }
warn() { warnings=$((warnings + 1)); }

declare -A size_allow=() fetch_allow=()

# Reads "<count> <path>" lines into the named associative array.
load_allowlist() {
  local file=$1
  local -n target=$2
  local count path
  [ -f "$file" ] || return 0
  while read -r count path; do
    case "$count" in ''|'#'*) continue ;; esac
    target["$path"]=$count
  done < "$file"
}

frontend_sources() {
  find "$ROOT/frontend/src" -type f \( -name '*.svelte' -o -name '*.ts' \) \
    -not -name '*.gen.ts' -print0 | sort -z
}

count_fetch() { grep -cE '\bfetch\(' "$1" || true; }

# Rule 1: no Rust source file over the limit, tests excluded.
check_rust_size() {
  local dir="$ROOT/backend/crates" file lines
  [ -d "$dir" ] || return 0
  while IFS= read -r -d '' file; do
    case "$file" in */tests/*|*/tests.rs|*_tests.rs) continue ;; esac
    lines=$(wc -l < "$file")
    if [ "$lines" -gt "$MAX_RUST_LINES" ]; then
      fail rust-size "${file#"$ROOT"/} has $lines lines (limit $MAX_RUST_LINES)"
    fi
  done < <(find "$dir" -path '*/src/*' -name '*.rs' -not -path '*/target/*' -print0)
}

# Rule 2: no frontend source file over the limit, except allowlisted ones that do not grow.
check_frontend_size() {
  local file rel lines allowed
  [ -d "$ROOT/frontend/src" ] || return 0
  while IFS= read -r -d '' file; do
    rel=${file#"$ROOT"/}
    lines=$(wc -l < "$file")
    allowed=${size_allow[$rel]:-}
    if [ "$lines" -gt "$MAX_LINES" ]; then
      if [ -z "$allowed" ]; then
        fail frontend-size "$rel has $lines lines (limit $MAX_LINES)"
      elif [ "$lines" -gt "$allowed" ]; then
        fail frontend-size "$rel grew from $allowed to $lines lines; an allowlisted file may only shrink"
      else
        warn
      fi
    elif [ -n "$allowed" ]; then
      fail frontend-size "$rel is within the limit now; remove it from ${SIZE_ALLOW#"$ROOT"/}"
    fi
  done < <(frontend_sources)
  for rel in "${!size_allow[@]}"; do
    [ -f "$ROOT/$rel" ] || fail frontend-size "$rel no longer exists; remove it from ${SIZE_ALLOW#"$ROOT"/}"
  done
}

# Rule 3: the core crate lists no HTTP, database or web framework crate.
check_core_deps() {
  local toml="$ROOT/backend/crates/core/Cargo.toml" hits
  [ -f "$toml" ] || return 0
  hits=$(grep -nE "^[[:space:]]*\"?($FORBIDDEN_CORE_DEPS)[A-Za-z0-9_-]*\"?[[:space:]]*(=|\.)|^\[.*dependencies\.\"?($FORBIDDEN_CORE_DEPS)" "$toml" || true)
  if [ -n "$hits" ]; then
    while IFS= read -r line; do
      fail core-deps "backend/crates/core/Cargo.toml:$line"
    done <<< "$hits"
  fi
}

# Rule 4: a provider module does not import another provider's module.
check_provider_imports() {
  local base="$ROOT/backend/crates/providers/src" dir a b hits
  local -a names=()
  [ -d "$base" ] || return 0
  for dir in "$base"/*/; do
    [ -d "$dir" ] || continue
    a=$(basename "$dir")
    [ "$a" = common ] || names+=("$a")
  done
  for a in "${names[@]}"; do
    for b in "${names[@]}"; do
      [ "$a" = "$b" ] && continue
      hits=$(grep -rnE --include='*.rs' "crate::$b(::|;|[[:space:]]|\$)|crate::\{[^}]*\b$b\b" "$base/$a" || true)
      [ -z "$hits" ] && continue
      while IFS= read -r line; do
        fail provider-import "${line#"$ROOT"/} (provider '$a' imports provider '$b')"
      done <<< "$hits"
    done
  done
}

# Rule 5: nothing in the new workspace refers to the legacy backend.
check_no_legacy() {
  local dir="$ROOT/backend/crates" hits
  [ -d "$dir" ] || return 0
  hits=$(grep -rnE --exclude-dir=target 'backend_legacy|backend-legacy' "$dir" || true)
  if [ -n "$hits" ]; then
    while IFS= read -r line; do
      fail legacy-reference "${line#"$ROOT"/}"
    done <<< "$hits"
  fi
}

# Rule 6: fetch( appears only in frontend/src/lib/api/, except allowlisted files that do not grow.
check_frontend_fetch() {
  local file rel count allowed
  [ -d "$ROOT/frontend/src" ] || return 0
  while IFS= read -r -d '' file; do
    rel=${file#"$ROOT"/}
    case "$rel" in frontend/src/lib/api/*) continue ;; esac
    count=$(count_fetch "$file")
    allowed=${fetch_allow[$rel]:-}
    if [ "$count" -gt 0 ]; then
      if [ -z "$allowed" ]; then
        fail frontend-fetch "$rel calls fetch( $count time(s); only frontend/src/lib/api/ may"
      elif [ "$count" -gt "$allowed" ]; then
        fail frontend-fetch "$rel went from $allowed to $count fetch( calls; an allowlisted file may only shrink"
      else
        warn
      fi
    elif [ -n "$allowed" ]; then
      fail frontend-fetch "$rel no longer calls fetch(; remove it from ${FETCH_ALLOW#"$ROOT"/}"
    fi
  done < <(frontend_sources)
  for rel in "${!fetch_allow[@]}"; do
    [ -f "$ROOT/$rel" ] || fail frontend-fetch "$rel no longer exists; remove it from ${FETCH_ALLOW#"$ROOT"/}"
  done
}

# Rule 7: hard-deleted legacy monolith, external *arr adapter, and loopback emulation stay deleted.
check_deleted_subsystems() {
  local rel
  for rel in \
    "backend-legacy" \
    "backend/crates/providers/src/arr" \
    "backend/crates/server/src/emulation" \
    "backend/crates/server/src/http/routes/library.rs"; do
    if [ -e "$ROOT/$rel" ]; then
      fail deleted-subsystem "$rel was hard-deleted in M4 and must not return"
    fi
  done
}

write_allowlists() {
  local file rel lines count
  mkdir -p "$ALLOW_DIR"
  {
    echo "# <lines> <path>: frontend files over $MAX_LINES lines. May shrink, never grow. See check-architecture.sh."
    while IFS= read -r -d '' file; do
      lines=$(wc -l < "$file")
      [ "$lines" -gt "$MAX_LINES" ] && echo "$lines ${file#"$ROOT"/}"
    done < <(frontend_sources)
  } > "$SIZE_ALLOW"
  {
    echo "# <count> <path>: frontend files outside lib/api/ that call fetch(. May shrink, never grow."
    while IFS= read -r -d '' file; do
      rel=${file#"$ROOT"/}
      case "$rel" in frontend/src/lib/api/*) continue ;; esac
      count=$(count_fetch "$file")
      [ "$count" -gt 0 ] && echo "$count $rel"
    done < <(frontend_sources)
  } > "$FETCH_ALLOW"
  echo "wrote $(grep -vc '^#' "$SIZE_ALLOW") size entries and $(grep -vc '^#' "$FETCH_ALLOW") fetch entries"
}

if [ "${1:-}" = "--write-allowlists" ]; then
  write_allowlists
  exit 0
fi

load_allowlist "$SIZE_ALLOW" size_allow
load_allowlist "$FETCH_ALLOW" fetch_allow

check_rust_size
check_frontend_size
check_core_deps
check_provider_imports
check_no_legacy
check_frontend_fetch
check_deleted_subsystems

if [ "$failures" -gt 0 ]; then
  echo "architecture check: $failures failure(s), $warnings allowlisted frontend offender(s)"
  exit 1
fi
echo "architecture check: ok ($warnings allowlisted frontend offender(s) remain)"
