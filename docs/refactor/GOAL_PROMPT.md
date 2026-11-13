# The `/goal` prompt

How to start a working session on the rewrite, and the prompt to paste.

## Before you paste

In a terminal on the VM:

```bash
cd /mnt/ssd/agent-workspace/flasharr
git switch v2
scripts/check-all.sh --frontend
```

The last lines must match the baseline in `ROADMAP.md` ("First ten minutes in a new session"). Then start `claude` in this folder.

## What `/goal` does

`/goal` sets a condition for the whole session. As seen earlier in this project, the condition is checked when Claude stops, and the check waits while background subagents are still running. So the prompt below states the end state as things that can be checked by command, and says what to show as evidence. It also says that waiting for an answer is an acceptable stopping point; without that sentence the goal check keeps pushing a session that is blocked on a question.

A goal sized to one milestone is deliberate. Usage limits were hit several times in M0 to M2, and a goal that spans several milestones spends tokens on re-checking a state that cannot change until the user answers something.

## The prompt (milestone M2)

```text
/goal Finish milestone M2 (Fshare download) of the Flasharr v2 rewrite and prove it on the staging instance.

Context: you are in /mnt/ssd/agent-workspace/flasharr on branch v2. Read, in this order: CLAUDE.md, docs/refactor/GUIDELINE.md, docs/refactor/ROADMAP.md (section "Step 1: finish M2"), then docs/refactor/tasks/M2-fshare-download.md. M0 and M1 are done; M2-1, M2-3, M2-4, M2-5 and M2-6 are merged.

Work: M2-7 (acquisitions API), then M2-8 (downloads screens), then M2-9 (staging check), in that order. One task = one branch v2-<task-id> created from v2, verified with scripts/check-all.sh (add --frontend when frontend/ changes), merged with --no-ff, and recorded in docs/refactor/RESULTS.md. Commit after every task. Run at most two subagents at a time and do small tasks yourself.

The goal is met only when all of this is true, and your final message shows the evidence for each point:
1. scripts/check-all.sh --frontend passes on v2. Paste its last lines; the Rust test count must be above 484.
2. docs/refactor/RESULTS.md has a table titled "M2 staging check" in which every M2 scenario of docs/refactor/ACCEPTANCE.md (the Part A scenarios tagged M2 and every Part B scenario tagged M2) is marked pass, or fail with the reason, or not testable with the reason. No M2 scenario is missing from the table.
3. curl http://192.168.1.112:8585/api/health reports the commit you finished on, and the production container flasharr is unchanged (the staging deploy script checks this and says so).
4. One small Fshare file was downloaded on staging end to end, including a container restart in the middle of the download that resumed from the .part file instead of starting over.

Stop and ask me before: using or reading any Fshare credential (item 4 needs an account on staging, so ask me how to provide it); touching anything on LXC 112 except the flasharr-staging container; changing a frozen port (docs/refactor/adr/0008-ports.md) or adding a dependency a task does not name; deleting anything you did not create. Never print or log a secret, never push, never deploy to production. If the same check fails twice after a fix, stop and report what you tried.

If you are blocked waiting for my answer, say so plainly in one message: what is finished, what is not, and exactly what you need from me. That is an acceptable place to stop until I answer.
```

## The full-run prompt (M2 to the cutover gate)

One goal that carries the work as far as it can go without you. It is built to be run again: after a usage limit, a blocker or a restart, paste the same prompt in a new session. The files hold the state (`ROADMAP.md`, `RESULTS.md`) and the prompt says to start at the first unfinished task.

It stops short of the production cutover on purpose: task M8-5 needs an explicit go-ahead from you in that session, and the one-day soak of M8-1 cannot finish inside a session. When you are ready to cut over, ask for the cutover prompt.

Remaining work when this was written: about 50 tasks (M2-7 to M2-9, M3, M4, M5, M6, M7, and M8-0 to M8-4). Forks cost 0.3 to 0.8 million tokens each (`GUIDELINE.md` section 5), so expect it to stop at usage limits more than once. That is why progress is recorded in files after every task and every milestone.

Staging proofs need accounts that cannot be entered before the plugin type exists in the deployed build (Fshare, TMDB and TVDB, Prowlarr, Stremio add-ons, TorBox, qBittorrent, Sonarr and Radarr). So the prompt does not stop at the first missing account: it finishes everything that does not need it, marks that proof blocked, and lists all blockers together at the end. Answer them, then paste the prompt again.

```text
/goal Take the Flasharr v2 rewrite from where it stands to the point where it is ready for the production cutover, proving each milestone on the staging instance.

Context: you are in /mnt/ssd/agent-workspace/flasharr on branch v2. Read CLAUDE.md, docs/refactor/GUIDELINE.md, docs/refactor/ROADMAP.md and docs/refactor/RESULTS.md. Find the first task that is not done and continue from there. This prompt may be run again in a new session after a usage limit or a blocker, so the files are the state: after every task and every milestone, update docs/refactor/RESULTS.md, and after every milestone update the status table and baseline numbers in docs/refactor/ROADMAP.md.

Work: milestones M2 to M7 in the dependency order of docs/refactor/REFACTOR_PLAN.md section 5, then M8-0 to M8-4. For each milestone: its kickoff task first (correct the task blocks against the code, assign every ACCEPTANCE.md scenario tagged for that milestone to a task); then its tasks from docs/refactor/tasks/; then its staging check (deploy with the staging deploy script, a scripted acceptance run in scripts/staging/, a results table in RESULTS.md). One task = one branch v2-<task-id> created from v2, verified with scripts/check-all.sh (add --frontend when frontend/ changes), merged with --no-ff, committed. Do the design tasks (M3-9a, M6-1) yourself and write down the reason for each choice; I will review them afterwards. Use the defaults in REFACTOR_PLAN.md section 7 for decisions D7 and D8. Run at most two subagents at a time and do small tasks yourself.

Blockers: staging proofs need accounts I have not given you (Fshare, TMDB and TVDB, Prowlarr, Stremio add-ons, TorBox, qBittorrent, Sonarr and Radarr). When a milestone's proof needs one you do not have, finish and merge every task of that milestone that does not need it, mark its staging check "blocked: needs <input>", continue with the milestones that do not depend on it, and list all blockers together in one message at the end. Mark a milestone blocked only after every unblocked task of it is done. Do not read production to get an account.

The goal is met when all of this is true, and your final message shows the evidence for each point:
1. scripts/check-all.sh --frontend passes on v2. Paste its last lines.
2. docs/refactor/RESULTS.md has a table "Status of M2 to M8" with one row per milestone: either done (its "staging check" table has every Part A and Part B scenario tagged for that milestone marked pass, or fail or not testable with the reason) or blocked (the named input, and the list of its finished tasks).
3. Staging runs the commit you finished on (curl http://192.168.1.112:8585/api/health) and the production container flasharr is unchanged (the staging deploy script checks this and says so).
4. M8-0, M8-2, M8-3 and M8-4 are done; M8-1's full acceptance run is done and the one-day soak is started, with a documented command that reports its verdict; docs/refactor/CUTOVER.md holds the exact cutover and rollback commands, written and not run.

Never do task M8-5. Stop and ask me before: touching anything on LXC 112 except the flasharr-staging container; changing a frozen port (docs/refactor/adr/0008-ports.md); adding a dependency a task does not name; deleting anything you did not create. Never print or log a secret, never push, never deploy to production. If the same check fails twice after a fix, stop and report what you tried.

When you stop for a usage limit, a blocker or any other reason, first update ROADMAP.md and RESULTS.md so that the next session starts at the right task, and say in one message what is finished, what is blocked, and what you need from me.
```

## The same prompt for the next milestones

Change three things: the milestone name, the file in `docs/refactor/tasks/`, and point 4. The first task of every milestone is its kickoff (`Mx-0`, described in `BRIEF.md`).

| Milestone | Task file | Tasks | Point 4 becomes | You will be asked for |
|---|---|---|---|---|
| M3 Search | `M3-search.md` | M3-0 to M3-10 | Every exit criterion at the top of the task file is shown on staging, one line of evidence each | TMDB and TVDB keys, Prowlarr, Stremio add-on URLs on staging |
| M4 Torrent path | `M4-torrent-path.md` | M4-0 to M4-8 | The same | TorBox key, a qBittorrent instance |
| M5 Sonarr and Radarr | `M5-sonarr-radarr.md` | M5-0 to M5-6 | The same, with a real Sonarr and Radarr and the tag-limited test of decision D4 | Sonarr and Radarr access |
| M6 qBittorrent manager | `M6-qbittorrent-manager.md` | M6-0 to M6-6 | The same | A qBittorrent instance |
| M7 Discovery and library | `M7-discovery-library.md` | M7-0 to M7-7 | The same | TMDB key, Sonarr and Radarr |
| M8 Cutover | `M8-cutover.md` | **M8-0 to M8-4 only** | The soak and acceptance run of M8-1 passed, the security review of M8-2 written, `CUTOVER.md` with exact rollback commands written | Nothing yet |

Never put M8-5 (the production cutover) in a `/goal`: it needs an explicit go-ahead from the user in that session, and a goal that pushes toward it works against that.
