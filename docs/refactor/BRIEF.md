# Subagent brief

Prepend the "Common brief" below to every delegated task, followed by the task block from `tasks/`.

## How to delegate cheaply

**Model tiers** used in the task blocks:

- **Cheap**: mechanical work with exact instructions, or applying a pattern that an earlier task established. Use the smallest model.
- **Mid**: porting and implementing inside one module with a spec to follow.
- **Top**: design tasks whose output other tasks copy, and the few tasks where a wrong decision is expensive. Do these in the main session or with the strongest model, and review the result yourself.

**Models (decision D9, updated 2026-11-11).** In the desktop session every subagent runs as a fork on the main session's model. A fork starts with the main session's whole conversation, so its brief can point at earlier text instead of repeating it. The cheaper tiers are mapped in `~/.claude/settings.json` to gateway aliases that this session cannot reach. Until that changes, a tier says how much review a task needs, not what it costs, and delegating pays only where it keeps a large read out of the main context or lets work run in parallel. A fresh subagent used about 39,000 tokens to answer a one-line test, before reading anything.

**Four things keep the cost down:**

1. **Specs first.** Task M0-9 reads the large legacy files once and writes short specs. Later agents read a spec of a few hundred lines, not a 5,000-line file.
2. **One Top task sets a pattern, Cheap tasks repeat it.** For example, M2-1 builds the first provider adapter with fixtures and contract tests; later adapters follow its layout.
3. **Small reading lists.** Every task block names the sections and files to read. An agent should not read anything else unless it reports why.
4. **Parallel lanes without shared files.** Each adapter and each feature folder belongs to one task at a time. Agents that run at the same time each work in their own git worktree, so their checkouts do not collide.

**Review:** a task is not done on the agent's word. Check the diff and the pasted verification output before merging.

## Common brief

```text
Repo: /mnt/ssd/agent-workspace/flasharr. Work on branch v2-<task-id>, created from branch v2 (git cannot hold both `v2` and `v2/...`).
Do not push. Do not deploy. Do not touch LXC 112 or the production container.

Read first: docs/refactor/ARCHITECTURE.md sections named in the task, then the files under "Read".
Legacy code is in backend-legacy/ and is reference only. Never edit it and never import from it.

Rules
1. Stay inside the files listed under "Create" and "Change". If another file must change, stop and
   report why.
2. Dependency rules are in ARCHITECTURE.md section 2. flasharr-core must not depend on axum, reqwest or
   rusqlite. Provider modules must not import each other.
3. No source file over 2000 lines, excluding tests. No function over 400 lines. Split before you reach
   the limit.
4. No unwrap, expect or panic outside tests. Return typed errors.
5. Every public function you add has a test. Port the legacy tests named in the task; do not drop a
   test without saying which and why.
6. When porting, keep the behaviour described in the spec. If the spec marks a rule FIX or DROP,
   follow the spec, not the legacy code. If the legacy code and the spec disagree and the spec does
   not say why, stop and report it.
7. Add no dependency that the task does not name. If you think one is needed, report it.
8. Never print, log or commit secrets. Do not read /opt/flasharr, .env files or the production
   database. Fixtures must have credentials, tokens, emails and private URLs replaced.
9. Logging uses tracing. No println.
10. Do not invent facts about external APIs. If the spec and the legacy code do not answer a
    question, write it under "Unsure" in your report.

Finish
- Run from backend/: cargo fmt --check, cargo clippy --workspace --all-targets, cargo test --workspace
- Run from the repo root: scripts/check-architecture.sh
- If you touched frontend/: npm run check, npm run lint, npm test, npm run build
- Paste the last lines of each command in your report.

Report format
1. What changed, in three to six bullets.
2. Files created and changed.
3. Verification output.
4. Legacy behaviour you deliberately did not carry over, with the reason.
5. Unsure: anything you could not confirm, and any place the task block was wrong.
```

## Kickoff tasks

Every milestone from M1 on has a task `Mx-0` with no block of its own. It is always the same job, done by the main session or the strongest model before any agent starts on that milestone:

1. Read `RESULTS.md` for the previous milestone and the specs and decision records the milestone's tasks cite.
2. Compare each task block with the code as it now is: file paths, trait names, dependencies between tasks.
3. Correct the task blocks, and add or remove tasks where the earlier work changed the picture.
4. Check that every scenario in `ACCEPTANCE.md` tagged with this milestone is covered by a task.
5. Record what changed in the plan and why in `RESULTS.md` under "Plan changes", then delegate. The user reads it after shipping (decision D10).

## Path note

Until task M0-1 lands, the legacy backend is at `backend/src`. After it, the same files are at `backend-legacy/src`. The task files use the path after M0-1.
