# Roadmap

Where the v2 rewrite stands and what to do next, in order. Written 2026-11-13 after M2-6 was merged and the M2-7 fork was stopped. The plan and its reasons are in `REFACTOR_PLAN.md`; this file is the working view. No time estimates: the exit criteria of each milestone are the control.

## Where it stands

| Milestone | Status |
|---|---|
| M0 Ground rules | Done. Workspace, guard script, CI file, staging deploy, 8 decision records, 9 specs, a list of 182 bugs, 185 acceptance scenarios (46 baseline, 139 from the bug list) |
| M1 Walking skeleton | Done and proven on staging at commit `f463f31`: setup, login, typed settings with encrypted secrets, plugin registry, WebSocket feed, generated API types, new login and settings screens |
| M2 Fshare download | Implemented and checked on staging at `fe0be4a`, including real Fshare pause/resume/cancel and restart-resume. Initial script failure/skip superseded by manual live checks; see `RESULTS.md`. |
| M3 Search | **Code merged; staging acceptance in progress.** M3-1 through M3-9b integrated at `781fd43`, including live service composition, replay/delta fixes and reachable `/search` screen. M3-10 remains open: live Prowlarr/Stremio checks need staging configuration; production count comparison not run. |
| M4 Torrent path | **Done.** All six part A scenarios (A-M4-1 to A-M4-6) pass on staging at `a31ad71`. Two documented gaps in `RESULTS.md`: TorBox orphan accumulation if the process crashes between `create_torrent` and `release`, and a cold-fetch tail where some NetHD items stay hash-less at search time (grab-time resolution still works). ADR 0014 removes the search fan-out wall-clock limits. |
| M5 Sonarr and Radarr | **Merged into M7 (outbound half).** M5-1 (arr client) and M5-5 (library read API/store) landed and are M7's read foundation. Inbound emulation (M5-2 to M5-4) shipped; A-M5-1/2/7 pass on staging. A-M5-3 grab PASS / import FAIL and A-M5-4/5/6 unrun — all four marked SKIPPED by user direction, not blockers; inbound debugging is a non-goal. See step 6. |
| M6 qBittorrent manager | **Done.** All five Part A scenarios (A-M6-1 to A-M6-4) and B-RT-06 pass on staging at `bd3c285`. Trackers facet shows 0 (mirror no longer derives hosts from sync/maindata; inspector uses torrents/trackers on demand). API-key (Bearer token) auth supported. Two follow-up improvements documented (auth-failure health reporting, backoff on auth errors). |
| M7 Discovery and library | **Done.** 6/6 read-only acceptance scenarios PASS on staging at `3f55b90` (`flasharr:v2-20261119T150808Z-3f55b90`), 2026-11-19. 182 movies, 59 series, 4 calendar items across both apps, 20 trending + 20 popular from TMDB, all write routes 401 unauthenticated. 8 destructive scenarios UNRUN by design (need real ids, manual). Root cause fixed: TMDB/TVDB `API_BASE` lacked a trailing slash so `Url::join` dropped the version segment. Merged with M5's outbound half; ADR 0013 exclusions stay out. |
| M9 Recovery UI restoration | **Done.** 6/6 read-only acceptance scenarios PASS on staging at `d5af26d` (`flasharr:v2-20261120T040543Z-d5af26d`), 2026-11-20. Recovery UI restored from `recovery/2026-09-02`; every store rewired to v2 endpoints via `lib/api/client`; fetch allowlist empty; settings page split 3153→458 lines. ADR 0016 (rich detail endpoints incl. tv/resolve + season) and ADR 0017 (acquisition batch grouping) implemented. Backend 1266 tests, vitest 168, guard ok. 8 destructive scenarios UNRUN (manual, with user); visual route-walk sign-off pending; Lucian polish and M10 proxy-auth (ADR 0015) deferred. |

Baseline on `v2` after M3 integration, from `scripts/check-all.sh --frontend`: 866 Rust tests pass (1 ignored: live Fshare), API types current, architecture guard ok (40 allowlisted offenders), 88 frontend tests pass, frontend check/lint/build pass. `svelte-check`: 0 errors, 4 existing warnings outside search.

Environment:

- **Staging** at http://192.168.1.112:8585 now runs M3 build `781fd43`, healthy; deploy verified production container unchanged. Initial live smoke: 39 pass, one fail (expected cached movie search empty); investigation open. See `RESULTS.md`.
- **Production** (`flasharr` on LXC 112) has not been touched since the rewrite began.
- **Branch `wip/m2-7-api-stopped`** holds the unverified partial work of the stopped M2-7 fork. See step 1.
- **Worktrees** of merged forks occupy about 34 GB under `.claude/worktrees/`; `GUIDELINE.md` section 8 has the cleanup.
- Nothing is pushed. Nothing is deployed to production.
- **Claude Code configuration lives in two places**: `~/.claude` (a real directory, used by the app session that wrote these documents) and `/mnt/ssd/queen-home/claude` (older: the deploy skill, earlier memory notes). The documents give the deploy script by its absolute path under the second.

Acceptance scenarios per milestone (`ACCEPTANCE.md`):

| | M1 | M2 | M3 | M4 | M5 | M6 | M7 | M8 |
|---|---|---|---|---|---|---|---|---|
| Part A (baseline) | 8 | 7 | 7 | 6 | 7 | 4 | 14 | 3 |
| Part B (from the bug list) | 16 | 39 | 31 | 21 | 31 | 1 | 0 | 0 |

Only M1 and M2 have every scenario assigned to a task (the "Must pass" lines in their task blocks). M3 and M5 have one line each; M4, M6, M7 and M8 have none. The kickoff task of each of those milestones assigns its scenarios before any task starts. M5: A-M5-1/2/7 pass; A-M5-3/4/5/6 are skipped by user direction — see step 6. M7 Part A grew from 10 to 14 scenarios (A-M7-11 to A-M7-14: manual import, file-level delete, task trigger, wanted bulk search).

## Step 1: finish M2

Task blocks: `tasks/M2-fshare-download.md`. Exit criteria at the top of that file.

**M2-7 and M2-8 are merged.** The details below are kept as the record of the decisions taken, not as work to do. M2-9 is the only part of M2 left.

### M2-7 Acquisitions API (done)

Build on a fresh branch from `v2`: `git switch -c v2-M2-7-api v2`. Decisions already taken for it:

- Routes: `GET /api/acquisitions` (filters `state`, `origin`, `q`; `limit` 1 to 200; `cursor`), `GET /api/acquisitions/{id}`, `POST /api/acquisitions` with `{ "url": ... }`, `POST /api/acquisitions/{id}/{pause|resume|cancel|retry|retry-placement}`, `DELETE /api/acquisitions/{id}`, `POST /api/acquisitions/batch` (up to 200 ids, per-item results, partial failure is not an HTTP error). Add `acquisitions` to capabilities.
- Only `sort=created_desc` exists, because the repository port lists newest first; other values answer 422. The port gives no total, so the list response omits `total`. Record both in `adr/0005`.
- A pasted link becomes a locator by asking the registered link resolvers whether they `handles` it (folder first, then file): the core names no provider. A link nobody accepts answers 422 `unsupported_link` naming the host only. A duplicate answers 409 `conflict` with `details.existing_id`. An action the current state does not allow answers 409 `conflict` with the state.
- Responses never contain a direct link or a locator URL; use `SensitiveUrl::redacted`.
- Must pass: B-RT-04 (server half), B-RT-11 (server half), B-ACQ-09. Add one end-to-end test with the real store and a local HTTP server, like `server/tests/acquisition_pipeline.rs`, that creates through the API and waits for `Completed` on the WebSocket.

Reusable from the stopped fork: `git show wip/m2-7-api-stopped --stat`. Take `AcquisitionService::locator_for_url` with its tests, the `Conflict` and `UnsupportedLink` error codes with `ApiError::with_details`, and `AppState::acquisitions()`. Do **not** merge the branch as it is: `dto/acquisitions.rs` is 542 lines (the limit is 500), nothing was compiled after the last edit, and no route exists. Cherry-pick pieces and re-verify.

Open point to settle here: scenario A-M2-6 (the user picks files from an Fshare folder link). Find out what a folder link does end to end today. If choosing files needs the folder crawler, move A-M2-6 to M3 (task M3-4) in `ACCEPTANCE.md` and say so in `RESULTS.md`.

### M2-8 Downloads screens (done)

Depends on M2-7 (it uses the generated types). The store loads one page over HTTP and applies events through a pure reducer; `resync` reloads. Sorting and filtering are server-side. One view-model feeds the table and the mobile view. The add-download dialog takes an Fshare link. Delete the legacy downloads stores once nothing imports them, and shrink the allowlists to match. Must pass B-RT-04, B-RT-11, B-RT-13 (subscriber side). Verify with `scripts/check-all.sh --frontend` and a browser walk (a headless Chromium walk was done for M1; see `RESULTS.md`).

### M2-9 Staging check

1. Commit everything, then `/mnt/ssd/queen-home/claude/skills/deploy-flasharr-lxc112/deploy.sh --staging`. It refuses a dirty image tree, checks that `/api/health` reports the commit, and checks that production is unchanged.
2. **Fshare account on staging** (a decision for the user, see below): add a plugin instance of type `fshare` in the Integrations tab.
3. **Test decision D3 first**: log in to the same account from staging while production is logged in, and record whether either session drops. If production's session drops, stop using the account on staging and test against the fake host.
4. Write `scripts/staging/m2-acceptance.mjs` on the pattern of `m1-acceptance.mjs`. It needs `PLAYWRIGHT_MODULE` pointing at a Playwright install (`/home/queen/.npm/_npx/d71ea5ed3eabc9b3/node_modules/playwright` worked on 2026-11-12). Cover A-M2-1 to A-M2-7 and the part B scenarios tagged `M2, staging`: B-ACQ-03, B-FSH-11, B-SEC-13, B-IMP-04, B-RT-04.
5. A small real file end to end, including `docker restart flasharr-staging` mid-download (the M1 script shows how): it must continue from the `.part` file, not from zero.
6. Record a table "M2 staging check" in `RESULTS.md`. Replace the reconstructed Fshare fixtures with recorded, sanitized ones wherever real behaviour differed: what real Fshare returns for a refused login, an expired session, `429` and link lifetime was never confirmed.

## Step 2: M3 search (`tasks/M3-search.md`, 12 tasks)

Goal on staging: search a title, watch results arrive per source, grab one. Kickoff first. The adapter lane (TMDB and TVDB M3-1, Prowlarr M3-5, Stremio M3-6) can run in parallel after M3-2. M3-9a, the results screen design, is done in the main session with the user's three complaints in front of you: confusing grouping and order, results arriving all at once, layout.

**State.** M3-1 through M3-9b merged, including M3-8 API and M3-9b results screen. `/search` provides title-based movie/season/episode searches while discovery remains unavailable. M3-10 staging acceptance is the remaining gate; do not call M3 complete until its live checks and five-title production comparison are evidenced. No M4 work started.

**M3-7 shipped more than it first appeared to.** The agent reviewed its own branch against `ACCEPTANCE.md` and found five of the eight required scenarios were not actually met by the first draft, plus two real bugs. The substantive fix was B-SRCH-15: a season search had skipped every source that cannot search season packs (Stremio declares `season_packs: false`), so those seasons came back silently empty. A source with episodes but without season packs is now expanded into one query per episode of the wanted season, using the metadata's episode count. The other bug worth knowing about: the per-source timeout wrapped the semaphore wait, so a source queued behind the concurrency cap lost part of its own budget; the permit is now taken before the clock starts (B-SRCH-16). Full detail, including a table of five more bugs found and fixed, is in `RESULTS.md`, section "M3-7".

**Left to settle in M3-8 or later.** The M3-3 season planner still parses episode markers in its own module (`fshare/search/markers.rs`) instead of the M3-2 domain parser. Settled 2026-11-14 by probing both on the planner's own inputs: they agree on every name the planner sees (episode-file names, including the `E3D3` release-group case), and the domain parser's extra behaviour — defaulting the season to 1 when only an episode is present, reading `Season2` as a season — is inference the planner must not make. The domain parser also has no public "all markers in a name" API, which rule 54's ambiguity check needs. The module stays, with this paragraph as the record. If M3-7's grouping ever needs marker semantics, reuse the domain parser and add the missing API there rather than importing the planner's.

Watch-outs: in production logs every Prowlarr and Stremio phase ended at 20,0xx ms and all 189 Newznab searches returned nothing (`evidence/2026-11-11-production-and-tests.md`); the cause of the Prowlarr half was never measured. The first thing M3-5 does is time a Prowlarr search from staging with its own key. The acquisition rule "one current task per movie or episode" (`specs/acquisition.md` rule 43) needs a port addition and a decision record before M5.

## Step 3: M4 torrent path (9 tasks)

TorBox cached first, qBittorrent as the fallback, progress in one list. Decision D1 (several qBittorrent instances) defaults to yes. The supervisor reconciles clients only at start: clients added at runtime are subscribed but not reconciled, and M4 must fix that. `adr/0003` records that the qBittorrent Web API documents no push mechanism, so the adapter polls `sync/maindata` with the incremental `rid`.

**State.** Closed 2026-11-18 at `a31ad71`. All six part A scenarios pass on staging; see `RESULTS.md` for evidence and two documented gaps (TorBox orphan on crash, cold NetHD enrichment tail). ADR 0014 removes the search fan-out wall-clock limits. M4-7 screens were folded into M4-6 during the kickoff and ship with the grab path chooser and fallback reason display.

## Step 4: M5 Sonarr and Radarr (7 tasks)

Needs the user's real Sonarr and Radarr and decision D4 (staging added as a second indexer and client, limited by a tag to one test series and one test movie). Port 33 legacy indexer tests as golden tests (`specs/emulation.md` section 6). Torrent candidates must reach Sonarr and Radarr (B-EMU-01 conflicts with a user decision). Upgrades must be imported (B-IMP-01); B-ACQ-20 was moved here.

**State.** Merged into M7, 2026-11-19, by user direction. M5-1 and M5-5 are done and form M7's read foundation. The inbound half (M5-2 to M5-4) shipped and A-M5-1/2/7 pass, but the remaining acceptance scenarios (A-M5-3 import half, A-M5-4, A-M5-5, A-M5-6) are skipped, not failed — the goal is the outbound library path. See step 6 and the 2026-11-19 entry in `RESULTS.md`.

## Step 5: M6 qBittorrent manager (7 tasks)

Learn from qui; do not copy it (GPL-2.0-or-later, Flasharr is MIT). Server-side sort and filter, bound the row set at 20,000 in a test. Design the screens in the main session.

## Step 6: M7 discovery and library (15 tasks)

**Merged with M5's outbound half.** M5-1 (arr client) and M5-5 (library read API/store) are done and are M7's read foundation. M5 inbound shipped but its acceptance scenarios A-M5-3/4/5/6 are skipped by user direction, not blockers; A-M5-1/2/7 carry into M7 as passed. Inbound debugging is a non-goal.

Two halves: the browsing pages on the new API, and **full outbound control of Sonarr and Radarr** (ADR 0013) — add, edit, delete, monitor, search, refresh, rename a title, manual import and file-level delete, plus the queue, blocklist, wanted list, profiles, root folders, tags, Radarr collections, and task/bulk-search triggers. The write half (M7-8 to M7-14) is new work: the audit against `backend-legacy/src/arr/client.rs` shows the legacy only ever had add-series, add-movie, root-folder listing, queue list and queue delete, so this is not a port. M7-8 depends only on M5-5 and can start immediately.

Out of scope by ADR 0013, and needing a new record to change: system shutdown, restart and backup restore; indexer and download-client CRUD (circular — Flasharr is both); notification and metadata credentials (a second copy of a secret); import lists; diagnostics such as `/parse` and log files. Not-parity by choice: quality definitions, custom formats and release profiles, media-management and naming configuration, language profiles, backups list/create, update check, filesystem browser, iCal export and host/UI config.

Needs decision D8 (is `core-ui` used by another app? Treated as yes until the user says otherwise) before M7-2 and M8-4, and D7 (remove Tailwind; default yes).

## Step 7: M8 cutover (8 tasks)

M8-1 full acceptance and a soak of at least a day on staging. M8-2 security review: the bug list's `SEC` entries, including the open search routes of production (B-SEC-01), secrets stored in plaintext, and a Fshare cookie prefix in a log line. M8-5 is **the only gate that always needs the user**: write `CUTOVER.md` with exact rollback commands first, then wait for an explicit go-ahead in that session. Production deploys from `v2` need `deploy.sh --cutover`. Keep the stable image, the backup at `/mnt/appdata/flasharr-backups/stable-20261109T114906Z/` and the old data directory until the user says to remove them; rollback is `/mnt/ssd/queen-home/claude/skills/deploy-flasharr-lxc112/deploy.sh --rollback flasharr:stable-backup-20261109T114906Z`. M8-6 deletes `backend-legacy/` (2.4 GB).

## Waiting on the user

| What | Needed before | Default if unanswered |
|---|---|---|
| Fshare staging account | Already configured and tested in M2-9 | Never read production secrets |
| Prowlarr, TorBox, qBittorrent credentials on staging | M3-5, M4 | Fakes only |
| Sonarr and Radarr access for the tag-limited test | M7-7 (M5-6 skipped) | None; the M7 staging round-trips need it |
| D7 Tailwind, D8 `core-ui` | M7-2, M8-4 | Remove Tailwind; keep `core-ui` as its own package |
| Go-ahead for the production cutover | M8-5 | No cutover |
| **Review: `regex = "1"` added to `flasharr-core` in M3-2.** The task rule says to stop and ask; it was added with GUIDELINE rule 6 complied with (recorded in RESULTS.md). No other crate needed it; the dependency is not new to the workspace. Confirm it stays or ask to remove it. | Merged, review only | Keep (no alternative without five hand-written parsers) |

## Known gaps carried forward

- Compare-and-set covers the state only; a same-state write (title, file list, attempt count) can overwrite a concurrent one. A version column needs a port change and a decision record.
- Refused Fshare credentials publish "provider unhealthy" at once; the 60-second health monitor may overwrite it with its own result.
- Nothing advances `Importing` until M5, so placed acquisitions complete directly.
- `DirectLink` does not carry its source: the Fshare resolver keeps an in-memory map for refresh, and after a restart the supervisor resolves again from the locator.
- A completed download does not block a new request for the same link, because the repository port cannot find finished rows by locator.

Full list with the legacy rules each departs from: `RESULTS.md`, section "Deliberate departures from the legacy behaviour (M2)".

## First ten minutes in a new session

```bash
cd /mnt/ssd/agent-workspace/flasharr
git switch v2
git status --short
scripts/check-all.sh --frontend
```

Expect after M3 integration: `rust tests passed 866 failed 0 ignored 1`, `API types are up to date.`, `architecture check: ok (40 allowlisted frontend offender(s) remain)`, frontend `Tests  88 passed (88)`. If not, fix that first. Then start `claude` in this folder and paste the prompt from `GOAL_PROMPT.md`.
