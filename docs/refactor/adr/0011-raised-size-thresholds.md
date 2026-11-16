# 0011. Raised size thresholds

## Context
Record 0001 and the guard rails in CLAUDE.md set two size limits: 500 lines per
source file (excluding tests) and 80 lines per function (clippy
`too_many_lines`). Both are enforced in CI — the file limit by
`scripts/check-architecture.sh`, the function limit by clippy through the
workspace lints.

During M5 the limits cost more than they bought. The Newznab emulation's
`search.rs` reached 517 lines and had to be split mid-task purely to satisfy
the guard, breaking up code that reads as one unit (the request builders, the
item builder and the link builder all belong to one protocol mapping). The
owner asked for the limits to be raised to 2000 lines per file and 400 lines
per function, and for the docs to follow.

The limits are a proxy for "split before a file becomes hard to read". At 500
lines the proxy fires often enough to interrupt work rather than to catch
genuine problems; the files that grew past it in M4 and M5 stayed readable.
Raising the limits keeps the guard as a backstop against runaway files while
stopping it from dictating the shape of ordinary modules.

## Decision
- File limit: **2000 lines**, excluding test files (`tests.rs`, `*_tests.rs`
  and anything under `tests/`), for both backend and frontend sources.
- Function limit: **400 lines**, via `too-many-lines-threshold = 400` in
  `backend/clippy.toml`.
- `scripts/check-architecture.sh` carries `MAX_LINES=2000`; its self-test
  (`scripts/check-architecture.test.sh`) exercises the new boundaries
  (2001 fails, 2000 passes, test files exempt).
- The frontend size allowlist starts empty again: no current file is over
  2000 lines, so every previous entry was removed. The shrink-only rule is
  unchanged for anything that lands on it in future.
- Docs updated: CLAUDE.md (guard rails), ARCHITECTURE.md §9/§10 wording,
  BRIEF.md, GUIDELINE.md. This record supersedes the two numbers in 0001's
  "Consequences"; the rest of 0001 stands.

Historical mentions of the old limits (RESULTS.md entries, task files under
`docs/refactor/tasks/`) are left as written: they record what was true when
they were written.

## What does not change
Everything else in the guard rails stays: `unsafe_code = "forbid"`,
`unwrap_used`/`expect_used`/`panic` denied outside tests, warnings fail CI,
the fetch allowlist, the forbidden-dependency grep on `flasharr-core`, and the
`backend-legacy/` isolation rules.

## Consequences
- Files may grow to four times the previous limit before the guard fires;
  review, not the guard, now carries the weight of keeping modules small.
- The clippy function limit rarely fires; the 80-line discipline was also
  enforced by habit, and that habit is no longer machine-checked at the old
  granularity.
- Checked on 2026-11-16: `scripts/check-architecture.sh` passes with
  `MAX_LINES=2000`; `scripts/check-architecture.test.sh` passes all 28 cases
  with the new boundaries; `cargo clippy --workspace --all-targets --locked
  -- -D warnings` is clean with the 400 threshold.
