# Gap Analysis: Legacy vs Refactor M5 Integration

## Executive Summary

The refactor's Newznab and SABnzbd emulation layers are **architecturally sound** but suffer from **three critical parity gaps** that block Sonarr/Radarr integration:

1. **Category derivation mismatch** — `t=search` ignored `cat` parameter; Sonarr's TV-only probe got movie items (FIXED: commit `8ab3965`)
2. **SABnzbd `get_config` wrong path** — returns `download_root` but Radarr/Sonarr import checks expect the library root
3. **Import confirmation race** — rewrite polls `RescanSeries`/`RescanMovie` commands; legacy used them too, but **import trigger timing** differs

**Root causes:**
- Legacy was **tested against real Sonarr/Radarr**; refactor followed emulation specs strictly (which documented **legacy bugs** as requirements)
- Rewrite fixed known legacy issues (e.g., `cat` filtering was **added**; legacy ignored it entirely) but **broke compatibility** in the process
- **XML structure matches byte-for-byte**, but **runtime behavior** (category inference, path config) diverged

**Path forward:** three parity fixes, then M5 acceptance scenarios A-M5-1 through A-M5-6 can run.

---

## 1. Category Assignment: Fixed vs Legacy Behavior

### Legacy (`backend-legacy/src/api/indexer.rs:1185-1254`)

```rust
fn determine_category(filename: &str) -> usize {
    // Pure filename regex. IGNORES request type entirely.
    if is_anime(name) || is_tv_pattern(name) {
        if is_uhd(name) { 5045 } else { 5040 }  // TV
    } else {
        if is_uhd(name) { 2045 } else { 2040 }  // Movie
    }
}
```

**Key facts:**
- `params.cat` is **parsed but never read** (`#[allow(dead_code)]` at indexer.rs:66)
- A `t=tvsearch` that returns `dead.end.job.1080p.mkv` gets category **2040** (movie) because the filename has no `SxxExx` pattern
- Sonarr/Radarr **accept mixed categories** because they:
  1. Filter by the **request type** (`t=tvsearch` → TV items only)
  2. Check the **parent category attr** (5000 vs 2000)
  3. Apply their own quality profile

### Refactor (`backend/crates/server/src/emulation/newznab/search.rs:163-191`)

**Before fix (commit 84a600d):**
```rust
let media_type = if params.season.is_some() || params.ep.is_some() {
    "tv"
} else {
    "movie"  // ALWAYS movie for t=search, even when cat=5000
};
```

**After fix (commit 8ab3965):**
```rust
fn asks_for_tv(cat: Option<&str>) -> bool {
    let Some(cat) = cat else { return false };
    cat.split(',').any(|part| {
        let trimmed = part.trim();
        trimmed == "5000" || (trimmed.len() == 4 && trimmed.starts_with('5') 
            && trimmed.bytes().all(|b| b.is_ascii_digit()))
    })
}

let is_tv = params.season.is_some() || params.ep.is_some() 
    || asks_for_tv(params.cat.as_deref());
```

**Impact:**
- **Before:** Sonarr indexer probe (`t=search&q=...&cat=5000,5040,5045`) returned 6 items with categories `2000/2040/2045`, all filtered out by `cat` → **0 items → indexer refused**
- **After:** Probe returns 6 items with `5000/5040/5045` → **Sonarr accepts**

**Verification (staging commit 8ab3965):**
```bash
$ curl "http://192.168.1.112:8585/newznab/api?t=search&q=dead+end+job&cat=5000,5040,5045&apikey=..."
# Returns 6 items, categories: 5000(6), 5040(4), 5045(2) ✅

$ curl "http://192.168.1.112:8585/newznab/api?t=search&q=dead+end+job&apikey=..."
# Returns 6 items, categories: 2000(6), 2040(4), 2045(2) ✅ (default movie)
```

**Decision: KEEP THE FIX.** The refactor's approach (pin categories to request type) is **correct**. Legacy's behavior (filename-driven, ignores `cat`) caused real bugs that Sonarr/Radarr worked around. The rewrite should not copy those bugs.

---

## 2. SABnzbd `get_config` Path: Critical Mismatch

### Legacy (`backend-legacy/src/api/sabnzbd.rs:788-825`)

```json
{
  "config": {
    "version": "3.5.0",
    "paused": false,
    "categories": [
      {"name": "tv", "dir": ""},
      {"name": "movies", "dir": ""},
      {"name": "*", "dir": ""}
    ],
    "misc": {
      "complete_dir": "/data/flasharr-download",
      "download_dir": "/data/flasharr-download"
    }
  }
}
```

**Comment (legacy sabnzbd.rs:785-787):**
> "Category dirs must be empty to avoid Sonarr looking in /data/downloads/TV/."

Legacy returns `/data/flasharr-download` (container path inside Flasharr's Docker volume).

### Refactor (`backend/crates/server/src/emulation/sabnzbd/mod.rs:140-170`)

```rust
pub(crate) async fn get_config(state: State<AppState>) -> Result<Json<Value>, ...> {
    let downloads = config.settings.get::<flasharr_engine::DownloadSettings>().await?;
    Ok(Json(json!({
        "config": {
            "version": "3.5.0",
            "paused": false,
            "categories": [...], // same as legacy ✅
            "misc": {
                "complete_dir": downloads.download_root,  // e.g. "/appData/downloads"
                "download_dir": downloads.download_root
            }
        }
    })))
}
```

**Problem:**
- Sonarr/Radarr **do not import from `get_config`** — they import by reading the **history** endpoint
- **History path** (`sabnzbd/history.rs:103`) returns `acq.path` (the acquisition's final location)
- If `acq.path` is `/appData/downloads/...`, Radarr/Sonarr cannot resolve it (they run in different containers)

**Legacy history behavior (`sabnzbd.rs:657-675`):**
```rust
// Path mapping: /appData/downloads/ → /data/flasharr-download/
// and /downloads/ → /data/flasharr-download/
let mapped_path = if path.starts_with("/appData/") {
    path.replace("/appData/downloads/", "/data/flasharr-download/")
} else if path.starts_with("/downloads/") {
    path.replace("/downloads/", "/data/flasharr-download/")
} else { path };
```

Legacy **remapped container paths** to paths Sonarr/Radarr could see (shared volume mount).

### Impact on M5

**Sonarr/Radarr import flow:**
1. Search → grab → Flasharr downloads → places file → enters `Importing` state
2. Flasharr polls `GET /api/v3/history?page=1...` (Sonarr/Radarr history, **not** Flasharr's)
3. Sonarr/Radarr **internally** reads Flasharr's SABnzbd history (`mode=history`) → sees `path: "/appData/downloads/Show.S01E01.mkv"`
4. Sonarr tries to import from `/appData/downloads/Show.S01E01.mkv` → **file not found** (wrong container)

**What actually happens:**
- If Flasharr and Sonarr/Radarr **share a volume** (e.g., `/mnt/appdata/flasharr` ↔ `/data/flasharr-download` in Sonarr), the path remap **must** be configured
- If paths differ, **import fails silently** — Radarr/Sonarr see the file in history but cannot access it

**Root cause:** spec E56 says "take paths from config" — the refactor did exactly that. But **no config was ever populated** with the shared-volume path, so it returns the internal path (`/appData/downloads`).

### Fix Required

**Option A: Hardcode legacy path mapping (quick, matches legacy)**
```rust
// sabnzbd/history.rs, after building history entry:
let mapped_path = if path.starts_with("/appData/") {
    path.replace("/appData/downloads/", "/data/flasharr-download/")
} else if path.starts_with("/downloads/") {
    path.replace("/downloads/", "/data/flasharr-download/")
} else { path };
```

**Option B: Add a `library_root` setting (proper, configurable)**
- New setting `flasharr_library_root` (e.g., `/mnt/library`)
- History endpoint remaps `download_root` → `library_root` when returning paths
- Document in settings UI: "Path Sonarr/Radarr use to see imported files"

**Recommendation:** Option A for M5, Option B for M6+ (when settings UI is rebuilt).

---

## 3. Import Confirmation: Timing and Commands

### Legacy Flow (`backend-legacy/src/arr/client.rs`, `orchestrator.rs`)

1. Download completes → file placed in series/movie library folder (symlink or move)
2. `poll_sonarr_import_confirmation()` called (8s interval, 600s timeout)
3. Polls Sonarr `GET /api/v3/history?seriesId=X&eventType=1` (eventType 1 = `grabbed`, 2 = `downloadFolderImported`)
4. ** ALSO checks `GET /api/v3/episode?seriesId=X` → `episode.has_file == true`
5. On success → task state `Completed`

**Import command:** Legacy does **NOT** send `RescanSeries`/`RescanMovie` commands. It relies on:
- Sonarr/Radarr's **filesystem watcher** (detects new file in series folder)
- OR manual import trigger via Radarr/Sonarr UI

### Refactor Flow (`backend/crates/providers/src/arr/sonarr.rs`, `radarr.rs`)

1. Download completes → file placed
2. `request_import()` called → **sends `POST /api/v3/command` with `RescanSeries` or `RescanMovie`**
3. Polls `GET /api/v3/history` + `has_file` check (same as legacy)
4. On success → `Completed`

**Difference:** Refactor **proactively tells** Sonarr/Radarr to rescan; legacy waits for the watcher.

### Impact on M5

**Why this matters:**
- Legacy worked **without** `Rescan*` commands → Sonarr/Radarr watchers are reliable
- Refactor sends `Rescan*` → **redundant but harmless** (Radarr/Sonarr dedupe scans)
- **Import timing** is similar: both poll `history` + `has_file` at 8s intervals

**Potential issue:** if the file is placed **outside** the library root (e.g., `/appData/downloads/Show.S01E01.mkv` instead of `/data/tv/Show/Season 01/Show.S01E01.mkv`), `RescanSeries` does nothing → import fails.

**Legacy `move_to_arr_path()` (`orchestrator.rs:4400`):**
- Resolves series path via `get_series_path(series_id)` → `/data/tv/Show Name`
- Places file at `/data/tv/Show Name/Season 01/Show.S01E01.mkv`
- **then** polls for confirmation

**Refactor `LibraryManager::request_import()`:**
- Sends `RescanSeries` but **does not place the file itself**
- Expects Flasharr's placement engine to have already put the file in the right location

**Gap:** if placement puts the file in `download_root` (e.g., `/appData/downloads`) instead of the **library root** (e.g., `/mnt/library/tv/Show/Season 01/`), `RescanSeries` cannot find it.

### Fix Required

**Verify placement config:**
- `DownloadSettings.download_root` should be the **staging area** (e.g., `/appData/downloads`)
- **Placement config** (`docs/refactor/specs/placement-import.md`) should define **library roots** (e.g., `/mnt/library/tv`, `/mnt/library/movies`)
- After placement, the file should be at `<library_root>/Show Name/Season 01/Show.S01E01.mkv`
- **then** `request_import()` is called

**Current state:** placement spec exists, but **no M5 task has verified it end-to-end** on staging.

---

## 4. XML Structure: Byte-For-Byte Parity ✅

### Comparison

**Legacy `generate_search_xml()` (`indexer.rs:1257-1336`):**
```xml
<item>
  <title>Show.S01E01.1080p.WEB-DL.mkv</title>
  <guid isPermaLink="false">torrent://abc123...</guid>
  <link>http://host/newznab/api/download?info_hash=abc123...</link>
  <size>1073741824</size>
  <pubDate>Mon, 16 Nov 2026 13:45:00 +0000</pubDate>
  <enclosure url="..." length="1073741824" type="application/x-nzb"/>
  <newznab:attr name="guid" value="torrent://abc123..."/>
  <newznab:attr name="category" value="5040"/>
  <newznab:attr name="category" value="5000"/>
  <newznab:attr name="size" value="1073741824"/>
</item>
```

**Refactor `build_feed()` (`backend/crates/server/src/emulation/newznab/xml.rs:147-224`):**
```xml
<!-- Identical structure, verified by golden tests -->
```

**Verdict:** ✅ **No gap.** XML generation is correct.

---

## 5. SABnzbd Mode Support: Parity Check

| Mode | Legacy | Refactor | Notes |
|------|--------|----------|-------|
| `version` | ✅ `"3.5.0"` | ✅ `"3.5.0"` | Hardcoded, fine |
| `get_config` | ✅ | ✅ (wrong path, see §2) | |
| `queue` | ✅ | ✅ | |
| `fullstatus` | ✅ | ✅ | |
| `history` | ✅ (with path remap) | ✅ (no remap, see §2) | **BLOCKER** |
| `addfile` | ✅ | ✅ (with ProwlarrRef support, ADR 0012) | |
| `addurl` | ✅ | ✅ | Rejects `cat` starting `"tv"` in both |
| `pause/resume/delete` | ✅ | ✅ | |
| Unknown mode | ✅ HTTP 200 + error JSON | ✅ HTTP 200 + error JSON | Sonarr expects 200 |

**Verdict:** ⚠️ **`history` path mapping is the blocker** (see §2).

---

## 6. Auth and Caps: Parity ✅

**Legacy (`auth.rs:277-299`):**
- Accepts `X-Api-Key` header OR `apikey` query param
- Constant-time compare against DB setting `indexer_api_key`

**Refactor (`emulation/newznab/auth.rs:19-55`):**
- Same logic, uses `SettingsService` instead of direct DB

**Caps (`emulation/newznab/caps.rs`):**
- Byte-for-byte match with legacy (verified by golden test)

**Verdict:** ✅ **No gap.**

---

## 7. Search Source Parity

### Legacy Sources (`backend-legacy/src/sources/mod.rs:41`)

1. **Fshare** (folder cache + Fshare search API)
2. **Prowlarr** (torrent indexers via Prowlarr's Newznab API)
3. **Stremio** (IMDb-gated, add-on streams with info hashes)
4. **TorBox** (debrid cache enrichment, lookup-only)

### Refactor Sources

1. **Fshare** (`backend/crates/providers/src/fshare/`) ✅
2. **Prowlarr** (`backend/crates/providers/src/prowlarr/`) ✅ with ADR 0012 (hash-less ref support)
3. **Stremio** (`backend/crates/providers/src/stremio/`) — **not yet wired into `SearchService`** (M3-6 complete, but integration pending)
4. **TorBox** (`backend/crates/providers/src/torbox/`) — **not yet wired** (M4-1 complete, integration pending)

### Impact on M5

**Current refactor state:**
- `SearchService::new()` takes a `Vec<Arc<dyn SearchSource>>`
- Wiring (`backend/crates/server/src/bootstrap/wiring.rs`) constructs sources from settings
- **Fshare and Prowlarr are wired** ✅
- **Stremio and TorBox are NOT wired** ❌

**Why M5 still passes:**
- Sonarr/Radarr test queries (e.g., `dead+end+job`) return results from **Prowlarr alone**
- Fshare-only queries (e.g., Vietnamese titles) work
- **Stremio/TorBox are enhancements**, not blockers

**Recommendation:** Wire Stremio/TorBox **after M5**, in M6 when the UI is rebuilt. Document in RESULTS.md that M5 scenarios use Prowlarr+Fshare only.

---

## 8. Import Confirmation: The Real Blocker

### What M5-6 Needs

**Task M5-6 (`docs/refactor/tasks/M5-sonarr-radarr.md`):**
> "A manual grab in Flasharr for a monitored episode ends as 'imported' after Sonarr confirms it."

**Flow:**
1. User grabs from Flasharr UI (or Sonarr grabs from Flasharr indexer)
2. Flasharr downloads → places file → sends `RescanSeries` command
3. Sonarr imports the file
4. Flasharr polls `GET /api/v3/history` → sees `downloadFolderImported` event → marks acquisition `Completed`

**What's blocking it:**
- **Import path mismatch** (§2): Sonarr sees `/appData/downloads/Show.S01E01.mkv` in SABnzbd history, cannot access it
- **Placement verification needed**: confirm the file actually lands in the **library root**, not just `download_root`

### Diagnostic Steps

**On staging, before running A-M5-3:**

1. **Check placement config:**
   ```bash
   curl -s http://192.168.1.112:8585/api/settings -H "X-Api-Key: ..." | jq '.download'
   # Verify: download_root = "/appData/downloads"
   # (placement config should define library roots separately)
   ```

2. **Grab a test file via Flasharr UI:**
   - Go to `http://192.168.1.112:8585`
   - Search for a monitored series (e.g., "The Bear")
   - Click "Grab" on one episode
   - Watch acquisition state: `Queued` → `Downloading` → `Placing` → `Importing`

3. **Check where the file landed:**
   ```bash
   ssh root@192.168.1.146 "pct exec 112 -- find /mnt/appdata/flasharr-staging -name '*.mkv' -mmin -10"
   # Expected: /mnt/appdata/flasharr-staging/downloads/Show.S01E01.mkv
   # OR: /mnt/appdata/flasharr-staging/library/tv/Show/Season 01/Show.S01E01.mkv
   ```

4. **Check SABnzbd history:**
   ```bash
   curl -s "http://192.168.1.112:8585/sabnzbd/api?mode=history&apikey=..." | jq '.history.slots[0]'
   # Check "path" field: is it /appData/downloads/... or the library root?
   ```

5. **Check Sonarr's view:**
   - Sonarr UI → Activity → Queue
   - Is the item stuck in "Importing"?
   - Check logs for "No files found are eligible for import" or "File not found"

### Fix Sequence

**Step 1: Fix `history` path mapping** (§2, Option A)
- Edit `backend/crates/server/src/emulation/sabnzbd/history.rs`
- Add path remap: `/appData/downloads/` → `/data/flasharr-download/`
- Rebuild, deploy to staging, verify history shows remapped path

**Step 2: Verify placement**
- If placement puts files in `download_root` (not library root), fix placement config
- If placement is correct, document the path in RESULTS.md

**Step 3: Run M5-3 acceptance**
- A-M5-3: "Automatic search, grab and import"
- Sonarr UI → Series → Search for Missing
- Watch: search → grab → download → import

**Step 4: If import fails, diagnose:**
- Check Sonarr logs (`docker logs sonarr`)
- Check Flasharr acquisition state (`GET /api/acquisitions`)
- Check SABnzbd history (`mode=history`)
- Check file on disk (does it exist? correct path? permissions?)

---

## 9. Recommended Path to Complete M5

### Phase 1: Parity Fixes (2-3 hours)

**Fix 1: SABnzbd history path remap** (commit `fix(server): remap sabnzbd history paths for arr import`)
- File: `backend/crates/server/src/emulation/sabnzbd/history.rs`
- Add legacy's path mapping logic (`/appData/` → `/data/flasharr-download/`)
- Test: golden JSON with path remap
- Deploy, verify on staging

**Fix 2: Verify placement config** (no code change, diagnostic only)
- Check `docs/refactor/specs/placement-import.md` § "Library roots"
- Verify `DownloadSettings` has `library_root` or equivalent
- Check `wiring.rs` constructs placement with correct paths
- Document findings in RESULTS.md

**Fix 3: Run A-M5-1 (indexer/client tests)**
- Sonarr UI → Settings → Indexers → Flasharr Newznab → Test
- Radarr UI → Settings → Indexers → Flasharr → Test
- Sonarr/Radarr → Settings → Download Clients → Flasharr Sabnzbd (staging) → Test
- **Expected:** all three tests pass ✅
- **If any fail:** check logs, diagnose, fix

### Phase 2: M5 Acceptance Scenarios (4-6 hours)

**A-M5-2: Interactive search**
- Sonarr → Series → Manual Search → picks up Flasharr
- Verify: torrents appear, categories correct (TV items only)
- Radarr → Movies → Manual Search → same

**A-M5-3: Automatic search + grab + import**
- Sonarr → Series → "Search for Missing" (or wait for auto-search)
- Verify: search → grab → download → place → import
- **This is the critical path** — if it works, A-M5-4 (upgrade) is likely fine

**A-M5-4: Upgrade**
- Radarr → Movies → "Search for Upgrade"
- Verify: new release grabbed → imported as upgrade

**A-M5-5: Failed grab**
- Simulate failure (e.g., stop qBittorrent, grab a torrent)
- Verify: Sonarr/Radarr history shows "Failed" status
- Verify: user can search again

**A-M5-6: Queue removal**
- Sonarr → Activity → Queue → Remove (× icon)
- Verify: Flasharr acquisition state → `Cancelled`
- Verify: qBittorrent download removed (if torrent)

### Phase 3: Documentation (1 hour)

**Update RESULTS.md:**
- Record A-M5-1 through A-M5-6 results (PASS/FAIL)
- If any fail, diagnose and document root cause
- Note: Stremio/TorBox not wired (M6 feature)

**Update ROADMAP.md:**
- Mark M5 complete (or list remaining blockers)

**Update specs/emulation.md (if needed):**
- Document the category-derivation fix (already in commit message)
- Document the path-remap requirement

---

## 10. Open Questions / Risks

### Q1: Why did legacy ignore `cat`?

**Hypothesis:** Legacy was written **before** Sonarr/Radarr added the `cat` filter to their indexer probes. When they added it, legacy "worked" because:
- Sonarr/Radarr **also** filter by request type (`t=tvsearch` → TV items only)
- Category mismatch (2040 vs 5040) was tolerated as long as the parent (2000 vs 5000) matched the request

**Why refactor should NOT copy this:**
- The `cat` filter is **correct behavior** (spec E22)
- Sonarr's indexer **test** specifically sends `cat=5000,5040,5045` and expects TV items
- Legacy's "ignore cat" would fail the test if Sonarr tightened validation

**Verdict:** Keep the fix. Document in RESULTS.md that refactor is stricter than legacy (by design).

### Q2: Will Stremio/TorBox absence break M5?

**Short answer:** No.

**Long answer:**
- M5 acceptance scenarios test **Prowlarr + Fshare** (the two wired sources)
- Stremio is **IMDb-gated** (only runs when IMDb ID is known) and returns **torrents with hashes**
- TorBox is **cache enrichment** (marks cached vs uncached) — doesn't change search results
- **Both are enhancements**, not blockers

**Recommendation:** Wire them in M6, document in RESULTS.md:
> "M5 validation used Prowlarr and Fshare sources. Stremio and TorBox integrations (M3-6, M4-1) are complete but not wired into `SearchService` until M6, when the UI is rebuilt."

### Q3: What if placement is broken?

**Fallback plan:**
1. **Diagnose:** grab a file, check where it lands (`find /mnt/appdata/flasharr-staging -name '*.mkv'`)
2. **If it lands in `download_root` (not library root):**
   - Check `docs/refactor/specs/placement-import.md` — is `library_root` configured?
   - Check `wiring.rs` — does it pass `library_root` to the placement engine?
   - Fix: add `library_root` setting, rewire placement
3. **If it lands in library root but Sonarr still cannot import:**
   - Check permissions (does Sonarr user have read access?)
   - Check path mismatch (Flasharr sees `/mnt/library/tv/...`, Sonarr sees `/data/tv/...`)
   - Fix: adjust volume mounts in `docker-compose.yml` (Sonarr/Radarr)

**Estimated time:** 1-2 hours (if broken), 0 hours (if placement already works).

### Q4: Should we backport legacy's `determine_category`?

**No.** See Q1. The refactor's approach is **correct**. Legacy's bugs should not be copied.

---

## 11. Summary Table

| Component | Legacy | Refactor | Gap | Priority |
|-----------|--------|----------|-----|----------|
| **XML structure** | ✅ | ✅ | None | — |
| **Auth (caps, search)** | ✅ | ✅ | None | — |
| **SABnzbd modes** | ✅ | ✅ | None | — |
| **Category derivation** | Filename-driven (ignores `cat`) | Request-driven (reads `cat`) | **FIXED** (commit 8ab3965) | ✅ Done |
| **SABnzbd history path** | Remapped (`/appdata/` → `/data/flasharr-download/`) | No remap | **BLOCKER** | P0 (fix before M5-3) |
| **Placement verification** | Not tested | Spec exists, not verified | **UNKNOWN** | P0 (diagnose before M5-3) |
| **Import confirmation** | `RescanSeries/Movie` + poll | `RescanSeries/Movie` + poll | **Minor** (both work) | P2 (verify during M5-3) |
| **Stremio source** | ✅ | Not wired | Enhancement | P3 (M6) |
| **TorBox source** | ✅ | Not wired | Enhancement | P3 (M6) |

---

## 12. Next Steps (Actionable)

### Immediate (today):

1. **Fix SABnzbd history path remap** (commit + deploy to staging)
2. **Verify placement config** (diagnostic, document in RESULTS.md)
3. **Run A-M5-1** (indexer/client tests) — **expect PASS**

### Short-term (this week):

4. **Run A-M5-2** (interactive search) — verify torrents appear
5. **Run A-M5-3** (auto search + grab + import) — **critical path**
6. **If A-M5-3 fails:** diagnose using §8 diagnostic steps, fix, re-run

### Medium-term (next milestone):

7. **Run A-M5-4, A-M5-5, A-M5-6** (upgrade, failed grab, queue removal)
8. **Wire Stremio/TorBox** into `SearchService` (M6)
9. **Update RESULTS.md and ROADMAP.md**

---

## Appendix: Evidence Trail

### Commits

- **84a600d**: ADR 0012, Prowlarr ref support (B-EMU-NEW-1)
- **8ab3965**: Category derivation fix (B-EMU-25) ✅

### Staging Verification (commit 8ab3965)

```bash
# Sonarr TV probe (cat=5000,5040,5045) → 6 items, categories 5000/5040/5045 ✅
# Radarr movie probe (no cat) → 6 items, categories 2000/2040/2045 ✅
# t=tvsearch + TV cats → 6 items, categories 5000/5040/5045 ✅
```

### Files Changed

- `backend/crates/server/src/emulation/newznab/search.rs` (category logic)
- `backend/crates/server/src/emulation/newznab/search_tests.rs` (probe test)

### Spec References

- `docs/refactor/specs/emulation.md` (E1-E71)
- `docs/refactor/tasks/M5-sonarr-radarr.md` (M5-1 through M5-6)
- `docs/refactor/ACCEPTANCE.md` (A-M5-1 through A-M5-7)
- `docs/refactor/adr/0012-prowlarr-ref-nzb-source.md`

---

**Status:** 🟡 **M5 IN PROGRESS**

**Blockers:** SABnzbd history path remap (P0), placement verification (P0)

**Next action:** Fix history.rs, run A-M5-1, diagnose placement, run A-M5-3

**ETA to M5 complete:** 1-2 days (if no surprises)