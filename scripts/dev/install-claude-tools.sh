#!/usr/bin/env bash
# Installs the Claude Code tools recommended for developing Flasharr.
#
#   scripts/dev/install-claude-tools.sh                  install the recommended set (scope: local)
#   scripts/dev/install-claude-tools.sh --dry-run        print what would run, change nothing
#   scripts/dev/install-claude-tools.sh --with-security  also add the two security plugins (for task M8-2)
#   scripts/dev/install-claude-tools.sh --scope project  share the plugins with everyone who clones the repo
#
# Recommended set, chosen for this stack (Rust workspace + Svelte 5 frontend):
#   rust-analyzer          rustup component, the language server behind rust-analyzer-lsp
#   rust-analyzer-lsp      official (Anthropic). Code intelligence for .rs files.   ~0 tokens per session
#   svelte                 official (sveltejs/ai-tools). Svelte MCP server, 2 skills, 1 agent, Svelte
#                          language server.                                         ~238 tokens + MCP tool schemas
#   claude-md-management   official (Anthropic). Audits and updates CLAUDE.md.      ~116 tokens per session
# Optional (--with-security):
#   security-guidance      official. Hooks: warnings on edits, diff review on Stop.  ~0 tokens always-on,
#                          but its Stop review calls a model on every stop
#   claude-security        official. Deep vulnerability scan on request.             ~608 tokens per session
#
# Token figures come from `claude plugin details` (Claude Code 2.1.323, 2026-11-13); they are
# estimates. The script prints the current figures again after installing.
#
# Why scope local: the default scope of `claude plugin install` is `user`, which edits
# ~/.claude/settings.json. Scope `local` writes .claude/settings.local.json of this repository
# only, so other projects do not pay for these plugins. Undo with:
#   claude plugin uninstall <name>@<marketplace> --scope local
#
# Deliberately not installed: ECC (~33,800 tokens per session), ruflo, MemPalace, Graphify,
# karpathy-skills. See the reasons in the conversation that produced this script.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
SCOPE=local
DRY=0
SECURITY=0

while [ $# -gt 0 ]; do
  case "$1" in
    --dry-run) DRY=1 ;;
    --with-security) SECURITY=1 ;;
    --scope)
      SCOPE="${2:?--scope needs a value: local, project or user}"
      shift
      ;;
    -h | --help)
      sed -n '2,/^set -euo/p' "$0" | sed '$d' | sed 's/^# \{0,1\}//'
      exit 0
      ;;
    *)
      echo "unknown option: $1 (try --help)" >&2
      exit 2
      ;;
  esac
  shift
done

case "$SCOPE" in local | project | user) ;; *)
  echo "--scope must be local, project or user" >&2
  exit 2
  ;; esac

command -v claude > /dev/null || {
  echo "The 'claude' command is not on PATH." >&2
  exit 1
}

failed=()
run() {
  echo "+ $*"
  [ "$DRY" -eq 1 ] && return 0
  "$@"
}

# The scope `local` and `project` belong to the project in the current directory.
cd "$ROOT"
echo "Flasharr checkout: $ROOT"
echo "Scope: $SCOPE$([ "$DRY" -eq 1 ] && echo '   (dry run: nothing is changed)')"
echo

# 1. rust-analyzer binary, needed by rust-analyzer-lsp.
if command -v rustup > /dev/null; then
  if rustup component list --installed 2> /dev/null | grep -q '^rust-analyzer'; then
    echo "rust-analyzer: already installed"
  else
    run rustup component add rust-analyzer || failed+=("rustup component add rust-analyzer")
  fi
else
  echo "rustup not found: install rust-analyzer yourself (see the rust-analyzer-lsp README)." >&2
  failed+=("rust-analyzer binary")
fi
echo

# 2. The Svelte marketplace, declared in the chosen scope only.
if claude plugin marketplace list 2> /dev/null | grep -q 'sveltejs/ai-tools'; then
  echo "marketplace sveltejs/ai-tools: already configured"
else
  run claude plugin marketplace add sveltejs/ai-tools --scope "$SCOPE" \
    || failed+=("marketplace sveltejs/ai-tools")
fi
echo

# 3. Plugins. Each is skipped when `claude plugin list` already shows it.
plugins=(
  "rust-analyzer-lsp@claude-plugins-official"
  "svelte@svelte"
  "claude-md-management@claude-plugins-official"
)
if [ "$SECURITY" -eq 1 ]; then
  plugins+=("security-guidance@claude-plugins-official" "claude-security@claude-plugins-official")
fi

installed_json="$(claude plugin list --json 2> /dev/null || echo '[]')"
for id in "${plugins[@]}"; do
  if grep -q "$id" <<< "$installed_json"; then
    echo "$id: already installed"
    continue
  fi
  run claude plugin install "$id" --scope "$SCOPE" || failed+=("$id")
done
echo

# 4. What it costs, from Claude Code itself.
if [ "$DRY" -eq 0 ]; then
  echo "Projected token cost per plugin (estimates):"
  for id in "${plugins[@]}"; do
    name="${id%@*}"
    claude plugin details "$name" 2> /dev/null \
      | awk -v n="$name" '/Always-on/ {print "  " n ": " $0}' || true
  done
  echo
fi

if [ "${#failed[@]}" -gt 0 ]; then
  echo "These steps failed:" >&2
  printf '  - %s\n' "${failed[@]}" >&2
  exit 1
fi
echo "Done. Start a new Claude Code session in this folder to load the plugins."
