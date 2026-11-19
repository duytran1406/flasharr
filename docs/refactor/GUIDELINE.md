# Working guideline

How to work on the Flasharr v2 rewrite, for a Claude Code session (or a person) picking it up. It is the long form of "How to work here" in `CLAUDE.md`. Where it states a fact about the project it comes from `RESULTS.md` or from a command that was run; where it states a lesson, the incident is named.

The four principles follow the structure of the `CLAUDE.md` in `multica-ai/andrej-karpathy-skills`, whose description says it derives from Andrej Karpathy's observations on LLM coding mistakes. That repository has no license, so nothing is copied: the wording here is original and adapted to this repository.

## 1. The four principles, and what enforces each

| Principle | In this repository | What checks it |
|---|---|---|
| **Think before you code** | Read in this order: `ARCHITECTURE.md`, the ADR the change touches, the spec in `specs/`, then the task block. Spec rules are tagged `KEEP`, `FIX` or `DROP`: follow the tag, not the legacy code. Write assumptions into `RESULTS.md` under "Plan changes". | A reviewer reading the diff against the task block and spec |
| **Simplicity first** | No source file over 2000 lines, no function over 400, no `unwrap`/`expect`/`panic` outside tests, no dependency the task does not name. A port is added only when a second implementation or a test fake needs it. | `cargo clippy -D warnings`, `scripts/check-architecture.sh` |
| **Surgical changes** | Each task block lists the files to create and change; stay inside them. `backend-legacy/` is read-only reference. Shared files take added lines only. | The guard (no reference to the legacy folder), the diff |
| **Goal-driven execution** | A task block names its "Must pass" bug scenarios and a verify command. A milestone is done when its staging check passes, not when the code compiles. | `scripts/check-all.sh`, the acceptance script, the table in `RESULTS.md` |

## 2. The loop for one task

1. **Start clean.** `git switch v2`, no uncommitted changes, then `scripts/check-all.sh`. It must pass before you start; if it does not, that is the task.
2. **Branch** `v2-<task-id>` from `v2` (git cannot hold both `v2` and `v2/...`). Say which commit you branched from.
3. **Read**: the task block in `docs/refactor/tasks/`, the specs and ADRs it cites, and its "Must pass" scenarios in `ACCEPTANCE.md`.
4. **State the plan in at most seven lines**, each step with the check that proves it.
5. **Tests first** where behaviour is specified, then the code. Port the legacy tests the task names; say which you drop and why.
6. **Verify**: `scripts/check-all.sh`, plus `--frontend` when `frontend/` changed. After any change to a DTO (even a doc comment) run `scripts/generate-api-types.sh` and commit the output.
7. **Commit** with a conventional message (`feat(core): ...`). Commit small and often: a session can stop at any moment.
8. **Merge** into `v2` with `git merge --no-ff v2-<task-id>`. Resolve conflicts, then run `scripts/check-all.sh` on the merged tree **before** committing the merge.
9. **Record** in `RESULTS.md`: what changed, every departure from the spec, every known gap.

## 3. The loop for one milestone

1. **Kickoff (`Mx-0`)**: read the previous milestone's results and the specs it cites; compare each task block with the code as it now is; correct the blocks; check every `ACCEPTANCE.md` scenario tagged `Mx` is assigned to a task (each task block ends with a "Must pass" line). Write what changed under "Plan changes" in `RESULTS.md`. See `BRIEF.md`, "Kickoff tasks".
2. **Build the tasks** in dependency order. Adapter tasks (TMDB, Prowlarr, Stremio, TorBox, qBittorrent, Sonarr/Radarr clients) are independent of each other and may run in parallel.
3. **Staging check**: deploy with `/mnt/ssd/queen-home/claude/skills/deploy-flasharr-lxc112/deploy.sh --staging`, run the scripted acceptance run (`scripts/staging/m1-acceptance.mjs` is the pattern), and record a table in `RESULTS.md` named "Mx staging check": scenario, pass or fail, what was observed.
4. The milestone is done when the exit criteria at the top of its task file hold.

## 4. When to stop and ask

The gates are listed in `CLAUDE.md`. Also stop and report when:

- a spec contradicts itself, the task, or another spec, and neither says why;
- the same check fails twice after a fix: say what you tried and what you think is wrong;
- an action is refused by the permission system. Do not look for another route to the same action; record it and ask.

Otherwise do not stop to ask: choose, write the assumption down, and go on.

## 5. Delegating to subagents, and what it costs

- **Cost, measured.** A fork (`subagent_type: fork`) inherits the whole conversation and ran at about 0.3 to 0.8 million tokens each: spec writers 0.32 to 0.43M, the store 0.62M, the placement step 0.69M, the engine 0.70M, the supervisor 0.78M. Usage limits were hit several times in M0 to M2, including a weekly limit.
- **So:** run at most two forks at a time; do small tasks in the main session; commit before delegating.
- **Models.** During M0 to M2 the aliases `sonnet`, `haiku` and `opus` resolved to gateway names (`doer-combo`, `executor-combo`, `architect-combo`) that the desktop app could not reach, so only forks worked there and web search failed for the same reason. On 2026-11-13 `~/.claude/settings.json` was changed: sonnet and haiku now point at `claude-sonnet-5-5[1m]` and `claude-haiku-5-5[1m]`, opus at `smart-combo`. A session started after that change should use the new names; that has not been tested. Try one one-line subagent and one web search before relying on either.
- **A good brief** names: the base commit (a fork's worktree may start on an unrelated commit, as two did, so its first command is `git checkout -b v2-<id> <commit>`); the task block; the files it may touch; the verify command; the report format in `BRIEF.md`. It says "do not delegate".
- **Never trust "done".** Re-run `scripts/check-all.sh` on the merged tree yourself.
- **A stopped or rate-limited agent may be unrecoverable** after the session restarts ("No transcript found"). Look in its worktree, commit what is there as a WIP commit on a `wip/...` branch, and start a fresh agent from the base. This was done for the stopped M2-7 fork: branch `wip/m2-7-api-stopped`.

## 6. Git and merge traps, from M0 to M2

- **A clean merge can still break the build.** Two clean merges both added `reqwest = ...` to `backend/Cargo.toml` and Cargo refused the duplicate key. Always run the checks after a merge.
- **A check that hides a failure is worse than none.** One merge was committed with a failing test because the shell pipeline's exit status came from `awk`, not `cargo test`. `scripts/check-all.sh` exists to stop at the first failure; do not pipe `cargo test` into something else.
- **Conflict hot spots:** `server/src/bootstrap/wiring.rs`, `http/state.rs`, `http/routes/mod.rs`, `http/dto/mod.rs`, `backend/Cargo.toml`, `Cargo.lock`. Keep both sides' additions. Open the `Store` once and share it. Share one `EventBus`. For `Cargo.lock`: `git checkout --theirs backend/Cargo.lock`, then `cargo check` regenerates it.
- **Run `cargo` from `backend/`.** The folder for generated TypeScript is set in `backend/.cargo/config.toml`; from elsewhere ts-rs writes `crates/server/bindings/` (git-ignored).
- **`save_if_state` writes the whole acquisition.** Save the copy you loaded and changed, never one rebuilt from scratch, or recorded progress is lost. Compare-and-set guards the state only.
- **Integration-test crates** carry `#![allow(clippy::unwrap_used, ...)]` at the top: clippy's "allowed in tests" setting does not cover their helper functions.
- **A frontend file over 2000 lines, or a `fetch(` outside `lib/api/`,** must already be on the allowlists and may only shrink. Never add an entry; remove one when the file complies.

## 7. Safety

- **Secrets:** never print, log or commit one. Do not read `/opt/flasharr`, `.env` files or the production database. Test fixtures have every credential, token, email and private URL replaced. Staging's admin login is in `~/.config/flasharr-staging/credentials.json` (mode 0600); do not print it.
- **Production** (container `flasharr` on LXC 112, image `sha256:e410e0aa...03bf` when last checked) is not touched before task M8-5. `deploy.sh` refuses a production deploy from a checkout of `v2`. The staging deploy verifies that the production container is unchanged afterwards.
- **Staging** (`flasharr-staging`, http://192.168.1.112:8585) may be deployed and redeployed freely. Approved side effects of staging tests: small real downloads, torrents in qBittorrent under the category `flasharr-staging`, tag-limited test entries in Sonarr and Radarr, a second Fshare login.
- **Do not push.** There is no CI run yet; `.github/workflows/ci.yml` has only been run command by command on this machine.

## 8. Housekeeping

Forks leave worktrees under `.claude/worktrees/` (about 34 GB at the time of writing, mostly build output). When their branches are merged, remove the clean ones:

```bash
git worktree list | awk 'NR>1 {print $1}' | while read -r w; do
  [ -z "$(git -C "$w" status --porcelain)" ] && git worktree remove "$w" && echo "removed $w"
done
git branch --merged v2 | grep -E '^\s+v2-' | xargs -r git branch -d
```

The first loop leaves any worktree with uncommitted changes alone. Check `git worktree list` before running it.
