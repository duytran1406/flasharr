# M11 prior-art round 2 — decypharr, torrra, hometube, NZBGet, unpackerr

Analysis run 2026-11-23 during T-B1. Ideas only, no code copied. Full reports
were delivered in-session; this file records the borrow list that survives
triage, folded into the ROADMAP candidates.

## Adopted direction (agrees with the M11 plan)

- **Native BT via librqbit confirmed** (torrra wraps libtorrent; rqbit's
  API covers everything the executor needs).
- **NNTP: defer** (NZBGet analysis). Borrowable designs without NNTP:
  article-granular resume ≈ our sidecar; pool-per-server priority fallback;
  health metric fail-early; repair/unrar as plan steps if ever needed.
- **Video resolvers: delegate DASH/HLS to yt-dlp as an external executor**
  (hometube delegates everything to yt-dlp). One Plan step, like qBittorrent
  was; quality-profile strategy maps to fallback/Waiting semantics. This is
  the YouTube/Bilibili path for the ROADMAP, cheaper than the HLS journal.

## Cherry-pick list (by effort)

Small:
- decypharr: submission dedup gate (singleflight + sliding window keyed on
  (provider, infohash)) for the SAB emulation, kills Sonarr redownload loops;
  log suppressed re-submits.
- decypharr: resolve ALL links before starting any transfer (batch invariant).
- decypharr: retry-safe progress deltas via a reported counter (compare
  engine tracker — already batched, verify no double-count on resume).
- decypharr: errno/syscall list for retryable socket errors in the engine.
- unpackerr: pre-flight volume check as Transient (header-inspected, not
  extension) when extraction becomes a step.
- torrra: metadata-only fetch mode for Resolving (rqbit: add with
  dont_download, resolve name/size before committing).
- torrra: progress DTO shape (ETA, ratio, per-file progress classes).
- torrra: result dedup on magnet URI with stable sort; unknown seeders sink.

Medium (ROADMAP candidates, need user go-ahead):
- **Extraction step between Downloading and Placing** (unpackerr): conditional
  plan step, skipped when no archive (magic-byte sniff); pre-extraction
  destination snapshot for crash resume; remnants cleanup on retry;
  bounded-extraction guards; free-space check; shell out to unrar/7z binaries
  (new dep needs an ADR). Note Radarr/Sonarr import breaks on archives —
  likely needed before production cutover for debrid/torrent downloads.
- decypharr: multi-season split at queue level (one grab → per-season child
  acquisitions, parent completes when children dispatch).
- decypharr: manual-import fallback (GET manualimport + POST ManualImport
  with importMode copy) for the Importing step.
- decypharr: arr recovery/fixer components for missed refreshes.

Anti-patterns recorded: substring error matching; unbounded worker pools;
absence-based completion detection; polling-only discovery; UI-trapped
business logic; per-tick SQLite writes; sliding windows without observability.
