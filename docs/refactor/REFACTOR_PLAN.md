# Flasharr refactor plan

Version 2.1, 2026-11-10. This replaces the first plan, which restructured the existing code in place. Version 2.1 records the decisions you made the same day (section 7) and the run mode (section 5).

The approach is **rewrite the core, keep the edges**: a new backend workspace built against plugin traits, with the provider clients, the parsing and scoring logic and the Sonarr/Radarr protocol emulation ported from the current code.

## Documents

| File | What it holds | Who reads it |
|---|---|---|
| `REFACTOR_PLAN.md` | Decisions, reasons, milestones, open items | You |
| `ROADMAP.md` | Where the work stands and what to do next, in order; what is waiting on you | You; whoever continues the work |
| `GUIDELINE.md` | How to work: the four principles, the loop for a task and a milestone, when to ask, delegation and cost, merge traps | Every session |
| `GOAL_PROMPT.md` | The `/goal` prompt to start a working session, and its variants for later milestones | You |
| `AUDIT.md` | Measured findings R1 to R33 about the current code | You; agents when a task cites a finding |
| `ARCHITECTURE.md` | Target layout, traits, state model, API and event conventions | Every agent |
| `BRIEF.md` | Common rules and report format for subagents; model tiers | Every agent |
| `tasks/M0…M8-*.md` | Task blocks per milestone | The agent doing that task |
| `specs/*.md` | Behaviour of the current code, written in M0 | Agents rewriting that area |
| `adr/*.md` | Architecture decision records, written in M0 | Everyone |
| `BUGS.md`, `ACCEPTANCE.md` | The bug list, derived without you from the code, tests, logs and read-only probing, and the scenarios each milestone must pass; written in M0 | You; whoever runs a staging check |
| `RESULTS.md` | What each staging check found | You |

`specs/`, `adr/`, `BUGS.md`, `ACCEPTANCE.md` and `RESULTS.md` do not exist yet. Tasks M0-7, M0-8 and M0-9 create the first four.

## 1. What you decided

From the survey of 2026-11-10.

| Topic | Decision |
|---|---|
| Keep | Newznab indexer emulation, SABnzbd emulation, login and setup wizard |
| Audience | Your homelab now, public release later |
| Automatic path | Sonarr/Radarr pick the release from candidates of all sources; Flasharr fetches it the fastest way |
| Manual path | You pick the release each time; the only automatic fallback is TorBox cached to qBittorrent |
| qBittorrent | Full manager, learning from qui |
| API | Any endpoint may change |
| Data | Fresh start; nothing is migrated from the current database |
| Rollout | Staging instance; production stays on the current image until a milestone is proven |
| Future plugins | More debrid services, file hosts and search sources. Not more torrent clients |
| Your involvement | None until the new version is ready to ship. The plan runs through and stops only before the production cutover |
| Realtime updates | WebSocket. You find the current updates over plain HTTP spammy and not realtime |
| Problems to fix | Half-finished features; broken download pipeline, torrent and TorBox path, and search; changes that break other things; results that are badly grouped, arrive all at once, and are hard to read |

## 2. Why rewrite the core

1. **Restructuring preserves behaviour, and the behaviour is what is broken.** You named the download pipeline, the torrent and TorBox path and search as not working. Splitting an 839-line function into files keeps its bugs.
2. **Nothing forces preservation.** No API stability, no data migration, and a staging instance to prove the new code while production keeps running.
3. **The core has the wrong shape for plugins.** There is no trait for a search source or download client (R27), dispatch is tied to the HTTP layer (R28), and the engine checks for TorBox by string (R29). Adding debrid services, hosts and sources means writing the pipeline against traits.
4. **There is no safety net to restructure against.** The tests do not compile (R1). The orchestrator has 20 tests for 5,487 lines; the Sonarr/Radarr client and the Fshare client have none. Inference: restructuring without tests is as risky as rewriting and slower.

## 3. Why keep the edges

1. **Provider clients hold knowledge that is expensive to rediscover**: how Fshare, TorBox, qBittorrent, Sonarr, Radarr and Stremio add-ons really behave.
2. **Parsing, scoring and emulation are the best-tested code**: 51 tests in the indexer file (33 of them exercise the indexer, per `specs/emulation.md` section 6), 38 on search, 31 on smart search. Sonarr and Radarr need the emulation to be protocol-exact.

| Part | Treatment |
|---|---|
| Acquisition pipeline and download engine | Rewrite against the new traits |
| Search orchestration | Rewrite with streamed, grouped results |
| Release parsing and scoring | Port with tests, split into small files |
| Provider clients | Port as adapters behind the traits |
| Newznab and SABnzbd emulation | Port the protocol behaviour and tests; connect to the new pipeline |
| Database | New schema with versioned migrations |
| HTTP API and realtime feed | Redesign: one error shape, typed, generated TypeScript types |
| Login and setup | Port and harden |
| Frontend | Keep the app; each slice replaces its data layer and its screens |

## 4. Costs and risks

| Risk | Mitigation |
|---|---|
| Edge-case handling buried in the old orchestrator is lost (restart recovery, file placement, error classes) | Task M0-9 writes a behaviour spec per area from the old code before anything is rewritten. Small tested helpers are ported, not rewritten |
| The rewrite grows into a second system that never ships | Vertical slices. Every milestone ends with something you can use on staging. Scope outside the survey answers is a non-goal |
| New code reproduces the old bugs because nobody wrote them down | Task M0-8 derives a bug list from the specs, the legacy tests, production logs and read-only probing, and turns it into acceptance scenarios; each slice must pass its scenarios. Accepted risk: a failure only you have seen can be missing until you try the new version |
| Sonarr and Radarr break on a subtle protocol difference | The 33 legacy tests that exercise the indexer (`specs/emulation.md` section 6) are ported as golden tests; M5 ends with a test against your real Sonarr and Radarr |
| Staging interferes with production (shared Fshare account, shared qBittorrent, shared Sonarr/Radarr) | Separate data and download folders, a staging category in qBittorrent, and decisions D3 and D4 below |
| More total work than restructuring | Accepted. Inference: no estimate was made; milestone exit criteria are the control |

## 5. Milestones

Each milestone after M1 is a vertical slice: backend, API and screens together, proven on staging.

| # | Milestone | Goal | You can do this on staging when it is done |
|---|---|---|---|
| M0 | Ground rules | Workspace, CI, guard rails, staging, decisions, specs of the old behaviour | See an empty server report its commit |
| M1 | Walking skeleton | Domain, traits, store, settings, plugin registry, auth, events, typed API, frontend shell | Run setup, log in, change a setting |
| M2 | Fshare download | New engine and acquisition pipeline, end to end for Fshare links | Paste an Fshare link and get the file, across a restart |
| M3 | Search | Streamed, grouped search over Fshare, Prowlarr and Stremio add-ons | Search a title and watch results arrive per source, then grab one |
| M4 | Torrent path | TorBox cache check and download, qBittorrent fallback and tracking | Grab a torrent: instant if cached, otherwise through qBittorrent |
| M5 | Sonarr and Radarr | Library, import confirmation, Newznab and SABnzbd emulation | Let Sonarr search, grab and import through Flasharr |
| M6 | qBittorrent manager | Server-side sort and filter, virtualized table, bulk actions, inspector | Manage every torrent in qBittorrent from Flasharr |
| M7 | Discovery and library | Trending, discover, detail, library and calendar pages on the new API | Browse and request from the home and discover pages |
| M8 | Cutover | Switch production, delete the legacy code, public-release readiness | Run production on the new version |

Order:

- M0, M1 and M2 run in sequence.
- **Adapter lane.** Once the traits are frozen (task M1-2), every provider adapter can be built in parallel by separate agents, because each lives in its own folder: TMDB and TVDB, Prowlarr, Stremio, TorBox, qBittorrent client, Sonarr/Radarr client. Their tasks are marked "adapter lane" in the task files.
- M3 and M4 depend on M2. M4's search integration depends on M3.
- M5 depends on M3 and M4. M6 depends on M4. M7 depends on M1 plus the TMDB and Sonarr/Radarr adapters.
- M8 is last.

**Run mode (decided 2026-11-10).** The plan runs through without waiting for you. Staging checks are run by the main session and recorded in `RESULTS.md`. The two design tasks (M3-9a, M6-1) produce a written design and a mock with the reason for each choice, for you to review after shipping. Decision records are written, not submitted for acceptance. The only gate is the production cutover (M8-5), which needs your explicit go-ahead.

Every milestone from M1 on starts with a kickoff task (`Mx-0`): re-read the specs and the previous milestone's results, and correct the task blocks before agents start. The task blocks for later milestones are written now so the scope is visible, and they will need adjusting.

## 6. Non-goals

- Segmented (multi-connection) downloads. The current engine is single-stream (R30) and the new one stays single-stream.
- Torrent clients other than qBittorrent.
- qui's cross-seed, automations and backup features. Run qui itself if you want them.
- Migrating the current database.
- Loading plugins at runtime. Plugins are compiled-in adapters selected by configuration.

## 7. Decisions

Recorded 2026-11-10. "My default" means you were not asked again and I took my recommendation; say so if you want it changed.

| ID | Decision | Outcome | Affects |
|---|---|---|---|
| D1 | One or many qBittorrent instances | **Many** (my default). The plugin registry holds configured instances for every plugin type anyway. Reversible until M4-3 | M1-12, M4-3 |
| D2 | Realtime transport | **WebSocket** (your choice). One socket per browser tab, topic subscriptions, batched deltas; see ARCHITECTURE section 8 | M0-7, M1-7, M1-9, M3-8, M6-4 |
| D3 | Staging and your Fshare account | **Same account, approved.** Tested once in M2-9; if the second login drops production's session, staging stops using the account | M2-9 |
| D4 | How staging talks to Sonarr and Radarr | **Approved:** a second indexer and download client limited by a tag to one test series and one test movie | M5-6 |
| D5 | Patch production now for the open search routes (R5) | **No.** Production stays unchanged until cutover, so R5 stays open on the LAN until M8. Task M0-10 is removed | none |
| D6 | Bug list | **Derived without you** (M0-8) | M0-8 |
| D7 | Tailwind | **Remove** (my default); it is imported and effectively unused (R20) | M8-4 |
| D8 | Is core-ui used by another app | Still unknown. Treated as shared and kept as its own package until you say otherwise | M7-2, M8-4 |
| D9 | Subagent model | **Every subagent runs on the main session's model, as a fork.** The cheaper tiers cannot work in this desktop session: `~/.claude/settings.json` maps them to gateway aliases (`doer-combo`, `executor-combo`, `architect-combo`) that the session cannot reach. A project-level override was tested, did not take effect, and was removed. On 2026-11-11 the Fable credits ran out and the session moved to Opus 5.5; a fork inherits the session's model, so forks keep working when the session model changes | all delegated tasks |
| D10 | Run mode | **Run through.** Stop only before the production cutover (M8-5) | all |
| D11 | Staging deploys | **Standing approval** to create and redeploy `flasharr-staging` on LXC 112. The production container is not touched before M8-5 | M0-6, staging checks |
| D12 | Credentials for staging | **Copied from production on LXC 112** by a script that does not print them | M1-11 |
| D13 | Side effects of staging tests | **Approved:** small real downloads through Fshare and TorBox; test torrents in qBittorrent under the category `flasharr-staging`; tag-limited test entries in Sonarr and Radarr; a second Fshare login | M2-9, M4-8, M5-6 |
| D14 | Download engine | Single-stream, with the file layout and resume records leaving room for segments later (my default) | M2-3 |

## 8. What was not verified

Answered since the first version: 522 of 527 legacy unit tests pass once the missing fixture is stubbed, and the 4 failures are the fixture's own tests; the frontend type check reports 0 errors and 5 warnings (`RESULTS.md`, M0).


- Whether `api/search.rs` and `sources/search.rs` duplicate logic, and whether `torbox/`, `debrid/` and `sources/torbox.rs` overlap. The spec tasks in M0-9 answer this.
- The cause of the image size increase (R26).
- Claims about external products made from memory: that qBittorrent has no push webhooks, and that browsers send cookies on a WebSocket upgrade and offer no automatic reconnect. Task M0-7 checks them against documentation before the decisions are recorded.
- What you experienced as updates that are "spamming and not realtime". The current frontend has six `setInterval` timers, one of them a 30-second poll, which does not explain it. Task M0-8 looks for the cause.
- Whether the cheaper subagent tiers work in a new session started in this folder, or after you change `~/.claude/settings.json`. Neither was tried.
- The crates proposed for type generation and migrations. Task M0-7 checks each one's current documentation before adopting it.
