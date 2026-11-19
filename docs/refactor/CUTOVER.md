# M8 Cutover Plan

Production deploy of the v2 rewrite. The legacy image, the legacy data,
and the legacy source tree are all gone after M8-6.

## Pre-flight (M8-1)

The `v2` branch is merged and tagged `v2-m8-ready`. Full gate passed:

- `scripts/check-all.sh --frontend` green
- `cargo test --workspace` green
- `npm test` green
- `npm run build` green

## Cutover (M8-4)

**With the user present in the session**, run:

```bash
/mnt/ssd/queen-home/claude/skills/deploy-flasharr-lxc112/deploy.sh --cutover
```

The script refuses if:
- The working tree is dirty (uncommitted changes in `backend/`, `frontend/`,
  `core-ui/`, `Dockerfile`, `docker-entrypoint.sh`, or `.dockerignore`).
- The production container is not running the legacy image
  (`flasharr:stable-backup-20261109T114906Z`).
- The backup tag is missing from the local registry.

On success, the script:
1. Tags the current legacy image as `flasharr:stable-backup-20261109T114906Z`.
2. Builds the new image from `v2`.
3. Tags it as `flasharr:production`.
4. Restarts the production container.

**Must pass:** `docker ps` shows `flasharr` running `flasharr:production`;
`GET /api/health` on the production host (http://192.168.1.112:8484) answers
`200`.

## Rollback (M8-3 drill, or emergency)

```bash
/mnt/ssd/queen-home/claude/skills/deploy-flasharr-lxc112/deploy.sh --rollback flasharr:stable-backup-20261109T114906Z
```

This retags the backup as `flasharr:production` and restarts the container.

**Verify rollback succeeded:**

```bash
docker image ls | grep flasharr
# Expected: flasharr:production points to the backup tag's image id.

docker ps --filter name=flasharr
# Expected: STATUS is "Up", IMAGE is flasharr:production.

curl -s http://192.168.1.112:8484/api/health | jq .
# Expected: 200 OK with the legacy build's health payload.
```

## Backup verification (pre-cutover)

Confirm the backup tag and data directory still exist before running
`--cutover`:

```bash
docker image ls | grep flasharr:stable-backup-20261109T114906Z
# Expected: one line with the tag and image id.

ls /mnt/appdata/flasharr-backups/stable-20261109T114906Z/
# Expected: the legacy data directory (appData/, config/, etc.).
```

## Post-cutover smoke (M8-5)

A manual grab in production for a well-known movie finishes as
`completed`. The user confirms the UI is usable.

**Must pass:** the grab completes; the user says "ship it".

## Post-cutover cleanup (only after the user confirms production is stable)

```bash
docker rmi flasharr:stable-backup-20261109T114906Z
rm -rf /mnt/appdata/flasharr-backups/stable-20261109T114906Z/
```

These commands are irreversible. Run them only after the user has
confirmed production is stable (typically 24–48 hours post-cutover).

## Legacy source tree deletion (M8-6)

```bash
git rm -r backend-legacy/
git commit -m "chore(M8-6): delete backend-legacy/ (2.4 GB)"
```

**Must pass:** `git ls-tree HEAD backend-legacy/` is empty.

## Open scenarios (M8-7)

The following acceptance scenarios remain open and are closed in M8-7:

- **M3-10:** live Prowlarr/Stremio five-title check on staging; production
  count comparison.
- **M5-6:** inbound chain acceptance (Sonarr/Radarr driving Flasharr as
  indexer + download client).
- **M7 destructive:** 8 scenarios (A-M7-3, A-M7-5, A-M7-6, A-M7-7,
  A-M7-11, A-M7-12, A-M7-13, A-M7-14) that need real Sonarr/Radarr ids
  and are run manually by the user.

Every scenario either passes or is recorded as a known gap in
`RESULTS.md`.
