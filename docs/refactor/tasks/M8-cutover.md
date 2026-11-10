# M8. Cutover and public readiness

**Goal:** production runs the new version, the legacy code is gone, and the repository is fit to publish.

**Exit criteria:**
- Production on LXC 112 runs the new image, and you have used it for an agreed period without falling back.
- The stable image and the old data directory are kept until you say otherwise.
- `backend-legacy/` is deleted.
- The frontend allowlists in the guard script are empty: no file over 500 lines, no `fetch(` outside `lib/api/`.
- A security review has no open high-severity finding.
- A new user can install from the README with no knowledge of your homelab.

| ID | Task | Tier | Depends on |
|---|---|---|---|
| M8-0 | Kickoff | Top | M5, M6, M7 |
| M8-1 | Full acceptance run and soak on staging | Cheap, main session | M8-0 |
| M8-2 | Security review | Top | M8-0 |
| M8-3 | Frontend cleanup | Cheap, one agent per folder | M7 |
| M8-4 | Styling tokens, Tailwind, core-ui | Top, then Cheap | M8-3 |
| M8-5 | Production cutover | Top, with you | M8-1, M8-2 |
| M8-6 | Delete legacy and simplify the build | Cheap | M8-5 |
| M8-7 | Documentation and public defaults | Mid | M8-6 |

---

### M8-1. Full acceptance run and soak on staging
- **Main session.** Run every scenario in `ACCEPTANCE.md` on one staging build. Then soak: leave staging running for at least one full day with scripted searches and small downloads at intervals, and check its logs, memory and restart count. Every defect goes into `BUGS.md` and is fixed before M8-5.
- **Finish with a summary for the user:** what passed, what could not be tested without them, and what they should try first on staging before approving the cutover.

### M8-2. Security review
- **Read:** AUDIT R5 to R8; ARCHITECTURE sections 5, 9 and 13.
- **Check and report, with evidence for each:**
  1. Every route requires a session or the API key, except the explicit public list (the router walk test from M1-6).
  2. No secret is returned by any endpoint, written to a log, or present in an event. Search the code for each secret-bearing type's use in a DTO.
  3. Every server-side fetch of a user-supplied URL goes through `net_guard`: Stremio add-ons, Prowlarr, qBittorrent, Sonarr, Radarr, torrent files.
  4. Placement cannot write outside the configured roots, including through names taken from release titles or torrent file lists.
  5. Uploaded `.torrent` and NZB-shaped documents are size-limited and parsed without panics.
  6. Session cookie flags, login throttling and API key comparison match `specs/settings-auth.md`.
  7. The container runs as a non-root user and the image has no build tools.
  8. Dependencies: run `cargo audit` and `npm audit` if available and list what they report.
- **Deliver:** `docs/refactor/SECURITY_REVIEW.md` with findings ranked by severity. Fixes are separate tasks.

### M8-3. Frontend cleanup
- **One agent per folder** still on the guard script's allowlists.
- **Do:** split remaining files over 500 lines by visible section. Move the remaining Svelte 4 stores (`toasts.ts`, `theme.ts`, `ui`) to rune classes. Replace the last `fetch(` calls with the API client. Remove `any` where the generated API types now give the type. Delete components that nothing imports (check with a search for each file name).
- **Verify:** both allowlist files are empty and the guard script runs those checks in failing mode.

### M8-4. Styling tokens, Tailwind, core-ui
- **Read:** AUDIT R20, R24; decisions D7 and D8.
- **Part A, Top:** list every colour literal in `.svelte` files with its count (1,125 hex and 571 `rgb()` or `rgba()` at audit time). Map each to an existing token in `core-ui/styles/tokens.css` or propose a new token. Write `docs/refactor/TOKENS.md`. Exact matches are replaced automatically; near matches are shown to the user first, because replacing them changes the look.
- **Part B, Cheap, one agent per component folder:** apply the map.
- **Part C:** apply decision D7 (remove or adopt Tailwind) and decision D8 (fold core-ui into the frontend, or keep it as a package and delete its unused exports).

### M8-5. Production cutover
- **With the user. Nothing here runs without an explicit go-ahead.**
- **Plan to write first** in `docs/refactor/CUTOVER.md`, then follow:
  1. Back up production with the existing skill: image tag, database snapshot, configuration.
  2. Stop the production container. Leave its data directory untouched.
  3. Start the new version on port 8484 with a new, empty data directory (fresh start was decided).
  4. Run setup. Credentials for Fshare, TorBox, qBittorrent, Prowlarr, Stremio add-ons, TMDB, Sonarr and Radarr are seeded with the script of M1-11 pointed at the new instance, or entered by the user.
  5. In Sonarr and Radarr, point the main indexer and download client at the new version with its new API key, and remove the staging tag restriction.
  6. Run a short list of smoke scenarios from `ACCEPTANCE.md`.
- **Rollback:** stop the new container, start the stable image against the untouched old data directory, and restore the old indexer and client settings in Sonarr and Radarr. Write these as exact commands in `CUTOVER.md` before starting.
- **Keep** the stable image, its backup and the old data directory until the user says to remove them.

### M8-6. Delete legacy and simplify the build
- **Read:** AUDIT R16, R25, R26.
- **Do:** delete `backend-legacy/`. Keep one Dockerfile and two compose files: one that builds from source and one that uses the published image. Merge the environment examples into one `.env.example` that lists only variables the new code reads. Compare image layers with `docker history` against the old stable image and record why the size differs; reduce it if a layer is unnecessary. Update the deploy skill to drop legacy paths.
- **Verify:** CI green; a clean clone builds with one command.

### M8-7. Documentation and public defaults
- **Do:**
  - README and install guide rewritten for the new version, with no address, path or name from this homelab.
  - Search the repository for `192.168.`, host names and personal paths and remove them.
  - API reference generated from the route list and DTOs; delete `docs/websocket-protocol.md` and document the event stream.
  - Defaults reviewed for a stranger's install: CORS closed, no default password, setup required, secrets key generated.
  - A plugin author's guide: the steps in ARCHITECTURE section 5 with one adapter as the worked example.
  - `SECURITY.md` with how to report a problem.
- **Verify:** follow the install guide on a clean machine or container and reach a logged-in dashboard.
