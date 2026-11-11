# Spec: settings, configuration and authentication (legacy behaviour)

Citations are relative to `backend-legacy/src`. `fe:` = `frontend/src`. `repo:` = repository root.
No secret value appears in this file. "Plaintext" means the value is stored unencrypted.

## 1. Purpose

- Where the legacy backend keeps configuration (config file, environment, the `settings` table), which values are secrets and how each is stored.
- How the browser signs in (one administrator, cookie session), how the indexer API key works, how login is throttled, and which route accepts which credential.
- The first-run flow: administrator creation, then the five-step setup wizard. New-design homes: `core/app/settings` and `core/app/auth` (ARCHITECTURE section 3).

## 2. Rules

### 2.1 Configuration loading

- R1. [KEEP] App-data directory = env `FLASHARR_APPDATA_DIR`, else `./appData`. Sub-directories `config`, `data`, `downloads`, `logs` are created at start (`config.rs:131-135`, `config.rs:163-172`, `main.rs:173`).
- R2. [KEEP] Config file = `<appdata>/config/config.toml` if it exists, else `./config.toml` (`config.rs:139-146`). Database = `<appdata>/data/flasharr.db` (`config.rs:150-160`). Logs go to stdout and to a daily-rolling JSON file `<appdata>/logs/flasharr.log`; filter from `RUST_LOG`, default `flasharr=debug,tower_http=debug` (`main.rs:176-189`).
- R3. [KEEP] Load order: built-in defaults, then the TOML file, then the environment (`main.rs:208-215`). A load failure panics.
- R4. [FIX certain] The environment layer is `Env::prefixed("FLASHARR_")` with no split (`main.rs:213`). It emits one flat lower-cased key per variable, so `FLASHARR_SERVER_PORT` becomes top-level `server_port`, which `Config` does not have, and is ignored. No nested config key can be set by an ordinary variable name. Checked against the vendored figment 0.10.19 source, `src/providers/env.rs:72-82` and `:98-99`.
- R5. [FIX certain] `server.host` is never used to bind: the listener is always `0.0.0.0:<server.port>` (`main.rs:628`). The value is only echoed back (`api/settings.rs:700`, `api/settings.rs:1163-1165`), so the indexer URL shown to the user is `http://0.0.0.0:8484/newznab` with the default.
- R6. [FIX certain] Config section `[indexer]` (`enabled`, `api_key`) is parsed (`config.rs:92-95`, `config.rs:120-123`) and never read. The API key check reads only the DB key `indexer_api_key` (`api/auth.rs:247-254`).
- R7. [FIX certain] `external.tmdb_cache_ttl_secs`, `external.fshare_cache_ttl_secs` and `fshare.session_id` have no reader (`config.rs:28-30`, `config.rs:48`; the only other use is a clear at `providers/fshare/accounts.rs:214`).
- R8. [KEEP] Sonarr and Radarr effective config = DB keys, falling back field by field to `[sonarr]` / `[radarr]`. Result is "not configured" unless enabled and URL and key are non-empty. `auto_import` defaults to true (`api/settings.rs:468-503`, `main.rs:329-330`).
- R9. [FIX certain] DB keys `download_directory`, `max_concurrent` and `segments_per_download` are written (`db/sqlite.rs:3180-3194`, `api/settings.rs:881-884`) and never read. Startup builds the download config from the config file only (`main.rs:233-236`). Download settings changed in the UI or the wizard are lost at restart, although the response says "saved and applied" (`api/settings.rs:899`).
- R10. [KEEP] TMDB and TVDB keys at startup = the decrypted DB value when a row exists, else `external.tmdb_api_key` / `external.tvdb_api_key`, whose defaults are env `TMDB_API_KEY` / `TVDB_API_KEY` (`main.rs:443-458`, `api/metadata_settings.rs:275-282`, `config.rs:36-37`).
- R11. [FIX suspected] Three different fallbacks exist for the same TMDB key: `config.external` (`main.rs:444`), the environment read directly by `runtime_key`, which the orchestrator uses (`api/metadata_settings.rs:266-273`, `downloader/orchestrator.rs:896`), and `constants::tmdb_api_key()` (`constants.rs:2-4`, `services/tmdb_service.rs:72`). A key set only in `config.toml` is seen by the first and not by the other two.
- R12. [FIX certain] Removing the Fshare account calls `save_config` on a clone of the in-memory config (`providers/fshare/accounts.rs:211-215`, `config.rs:175-187`). That config holds the Sonarr and Radarr keys merged from the DB (`main.rs:467-469`) and the TMDB and TVDB keys from the environment (`config.rs:36-37`), so these secrets are written to `config.toml` in plaintext together with every default.
- R13. [FIX suspected] qBittorrent config is stored twice: keys `qbittorrent_*` and row `default` of table `qbit_instances`. A settings save writes both (`api/settings.rs:1702-1764`); a settings read prefers the row (`api/settings.rs:1546-1557`); startup reads only the keys (`main.rs:332-365`); `api/qbittorrent.rs` (`/api/instances`) contains no `save_setting` call. After an instance edit the two can differ.
- R14. [FIX suspected] `FLASHARR_APPDATA_DIR` is resolved in four places with three spellings of the default: `./appData` (`config.rs:132-134`), `<cwd>/appData` (`main.rs:252-254`, `downloader/engine_simple.rs:162-166`), `appData` (`downloader/engine_simple.rs:97-99`).

### 2.2 Settings API (all under `/api/settings`, session required, `main.rs:521`)

- R15. [FIX suspected] `GET /` returns the startup config (`state.config`), not live values: server host and port, downloads, Sonarr, Radarr with masked keys (`api/settings.rs:695-721`). After `PUT /downloads` it disagrees with `GET /downloads`. The frontend reads it (`fe:lib/stores/settings.ts:85`).
- R16. [FIX certain] `PUT /` is a stub that always answers `success:false`, "not yet implemented" (`api/settings.rs:724-735`, TODO at `:728`). The frontend `saveSettings` sends `POST` to the same path, a method with no route, and has no caller (`fe:lib/stores/settings.ts:121-129`).
- R17. [KEEP] `GET /downloads` returns the orchestrator's live config (`api/settings.rs:738-746`). `PUT /downloads` creates the directory, writes and removes a test file, persists three keys, then applies the config live (`api/settings.rs:818-901`).
- R18. [KEEP] `GET /storage` reports `statvfs` figures for the live download directory: mounted, read-only, total, available, used, percent (`api/settings.rs:749-815`).
- R19. [KEEP] Secret masking in responses: empty stays empty; up to 8 characters become `****`; longer values show the first 4 and last 4 characters around `…` (`api/settings.rs:430-441`). A request value that is blank or contains `…`, `...` or `****` means "keep the stored secret" (`api/settings.rs:443-445`, `api/settings.rs:458-466`).
- R20. [KEEP] API key format rule: non-empty, ASCII only, no leading or trailing whitespace, no control characters (`api/settings.rs:447-456`).
- R21. [KEEP] `PUT /sonarr` and `PUT /radarr` run under one lock. When enabled, the key must pass R20 (else 400) and a live probe must succeed (else `success:false`, nothing saved). Four keys are saved in one transaction, the Arr client is reloaded and a change notice is broadcast (`api/settings.rs:952-1030`, `api/settings.rs:1081-1159`). The notice reaches WebSocket clients (`api/settings.rs:672-674`, `websocket/mod.rs:225`).
- R22. [KEEP] `POST /sonarr/test` and `/radarr/test` probe without saving; a disabled payload returns success "test skipped" (`api/settings.rs:1798-1877`).
- R23. [KEEP] `GET /integration-status` probes Sonarr, Radarr and Prowlarr concurrently and returns `enabled`, `configured`, `reachable`, `message`, `checked_at`, never a URL or key (`api/settings.rs:639-670`, `api/settings.rs:603-637`). Messages: Disabled, Not configured, Connected, Unreachable, Unknown (`api/settings.rs:574-586`).
- R24. [KEEP] `GET /indexer` returns the masked key, `enabled` = key is non-empty, and `indexer_url` (`api/settings.rs:1162-1180`). `PUT /indexer` stores a caller-chosen key after R19 and R20; the `enabled` field of the payload is ignored (`api/settings.rs:1183-1211`).
- R25. [KEEP] `POST /indexer/generate` creates `flasharr_` + 32 hex characters of a random UUID v4, stores it and returns it once in clear (`api/settings.rs:1213-1233`).
- R26. [KEEP] Prowlarr: `GET`, `PUT`, `POST /prowlarr/test`. Save has no probe; it stores five keys, bumps `torrent_search_generation` and broadcasts the change notice (`api/settings.rs:1235-1336`, `api/settings.rs:1779-1795`).
- R27. [KEEP] `torrent_search_generation` is set to the current time in milliseconds on every Prowlarr or TorBox change and is part of the Smart Search cache key (`api/settings.rs:1766-1777`, `api/smart_search.rs:397-402`).
- R28. [KEEP] TorBox: `PUT` resolves the key, clamps `cache_timeout_secs` to 1..10, rejects any `base_url` other than the fixed constant, and always stores the constant (`api/settings.rs:1344-1377`, `api/settings.rs:1674-1684`, `torbox/client.rs:9`). `DELETE` resets to disabled, empty key, timeout 3, show-cached true (`api/settings.rs:1444-1463`). `GET /torbox/profile` answers 409 `torbox_not_configured` or 502 `torbox_profile_unavailable` (`api/settings.rs:1379-1399`).
- R29. [FIX suspected] `sources/torbox.rs:461-463` reads `torbox_base_url` raw with default `https://api.torbox.app`, while the settings loader ignores the stored value and always returns the constant ending in `/v1/api` (`api/settings.rs:1681-1684`). The two disagree when the row is missing or holds an old origin-only value. This may contribute to the reported TorBox failures.
- R30. [KEEP] qBittorrent: `PUT` keeps the stored password when the payload one is blank or masked, validates the URL (http or https, no credentials, query or fragment, private hosts only unless env `FLASHARR_ALLOW_PUBLIC_QBIT_HOSTS=true`), saves, then reloads the instance manager and the orchestrator client. Poll interval is at least 2 s (`api/settings.rs:1471-1502`, `api/qbittorrent.rs:449-464`, `api/qbittorrent.rs:507-512`).
- R31. [KEEP] Metadata keys: `GET /metadata` lists `tmdb` and `tvdb` with `configured`, `source` (`database`, `environment`, `none`) and a mask of eight dots plus the last 4 characters (`api/metadata_settings.rs:123-174`). `PUT /metadata/:provider` validates (1 to 512 ASCII characters), probes the provider, encrypts, stores, swaps the key into the running service and clears the search and TMDB caches (`api/metadata_settings.rs:176-206`). `POST /metadata/:provider/test` probes a given key or the effective one (`api/metadata_settings.rs:216-235`).
- R32. [FIX suspected] `source` says `environment` for any fallback key, including one that came from `config.toml` (`api/metadata_settings.rs:130-138`).
- R33. [KEEP] Metadata key encryption: AES-256-GCM, random 12-byte nonce, stored as hex of nonce followed by ciphertext. Plaintext is `metadata:<provider>:api-key`, a zero byte, then the key; decryption fails on a scope mismatch (`api/metadata_settings.rs:77-83`, `stremio/registry.rs:75-108`). The 32-byte key comes from env `FLASHARR_ADDON_CONFIG_KEY` (64 hex characters), else from the file `<appdata>/data/stremio-addon.key`, created on first use with mode 0600 (`stremio/registry.rs:52-57`, `stremio/registry.rs:111-149`).
- R34. [KEEP] The Stremio add-on routes are mounted in the same router (`api/settings.rs:44-55`); they are specified in `stremio.md`.

### 2.3 Authentication

- R35. [KEEP] One administrator. `POST /api/auth/setup` answers 409 when any user exists, else validates, hashes, inserts and signs in. The insert is `INSERT … WHERE NOT EXISTS`, so only one of two racing requests wins (`api/auth.rs:85-113`, `db/sqlite.rs:2786-2804`). No other code creates a user.
- R36. [KEEP] Credential rules: username trimmed, 3 to 64 characters, ASCII letters, digits, `_`, `-`, `.`; password 12 to 256 bytes (`api/auth.rs:311-325`). Username lookup is case-insensitive (`db/sqlite.rs:2812`).
- R37. [KEEP] Passwords are hashed with `Argon2::default()` and a random salt from the OS generator; the PHC string is stored in `app_users.password_hash` (`api/auth.rs:327-333`). Verification parses the stored string and calls `verify_password` (`api/auth.rs:133-141`). The legacy code sets no Argon2 parameter itself.
- R38. [KEEP] Session creation: 32 random bytes, hex-encoded (64 characters), sent to the browser; only its SHA-256 hex is stored, in `app_sessions.token_hash`, with `expires_at` = now + 14 days (`api/auth.rs:22`, `api/auth.rs:341-348`, `api/auth.rs:377-379`).
- R39. [KEEP] Cookie: name `flasharr_session`; `Path=/; HttpOnly; SameSite=Lax; Max-Age=1209600`; `Secure` is added when the request has `X-Forwarded-Proto: https` or env `FLASHARR_COOKIE_SECURE=true` (`api/auth.rs:21`, `api/auth.rs:349-353`, `api/auth.rs:381-386`).
- R40. [KEEP] Session validity: absolute lifetime 14 days, idle limit 7 days. Each check deletes every expired or idle session, looks the hash up, and on success sets `last_seen_at` to now. `expires_at` and the cookie are never extended (`db/sqlite.rs:18`, `db/sqlite.rs:2837-2861`).
- R41. [KEEP] Revocation: logout deletes the row for the presented token and sends a cookie with `Max-Age=0` (`api/auth.rs:146-164`, `api/auth.rs:388-390`). A password change deletes every session of the user in the same transaction and also expires the cookie (`db/sqlite.rs:2875-2892`, `api/auth.rs:210-217`).
- R42. [KEEP] `POST /api/auth/change-password` needs a session; new password 12 to 256 bytes (400); current password must verify (401); new must differ from current (400) (`api/auth.rs:177-218`).
- R43. [KEEP] `GET /api/auth/setup-status` returns `configured`, `authenticated`, `username`; `GET /api/auth/session` returns the last two (`api/auth.rs:70-83`, `api/auth.rs:166-175`). The frontend uses only the first (`fe:lib/stores/auth.svelte.ts:33`).
- R44. [DROP] `GET /api/auth/verify` is named `verify_key` but only checks the session cookie (`api/auth.rs:220-231`, `api/auth.rs:256-258`) and no frontend file calls it. `GET /api/auth/session` likewise has no frontend caller.
- R45. [KEEP] Indexer API key check: the provided value must equal DB key `indexer_api_key`; an empty stored or provided value always fails (`api/auth.rs:247-254`). The key is read from the header `X-Api-Key`, else from the query parameter `apikey` (`api/auth.rs:282-290`).
- R46. [FIX suspected] The Newznab handler checks the query parameter `apikey` again for `search`, `tvsearch` and `movie` (`api/indexer.rs:156-158`, `:172-173`, `:187-188`). A request that passed the middleware with the header or with a session is then refused with 401.

### 2.4 Login throttling

- R47. [KEEP] Only `POST /api/auth/login` is throttled. A client with 8 or more failures inside a 60-second window gets 429 before any password check, so even the right password is refused until the window ends. The window starts at the first failure and is not extended. A successful login clears the counter. State is in memory and is lost on restart (`api/auth.rs:23-26`, `api/auth.rs:120-143`, `api/auth.rs:402-429`).
- R48. [FIX certain] The client identity is the first entry of `X-Forwarded-For`, or the literal `unknown` when the header is absent (`api/auth.rs:392-400`). All direct clients share one counter, so 8 failures from anyone lock everybody out, and a client that sends a different header value each time is never throttled.
- R49. [KEEP] There is no account lockout, no delay growth, and no throttle on `/api/auth/setup`, `/api/auth/change-password` or the API key check.

### 2.5 Route credentials, as mounted in `main.rs`

| Mount | Credential | Citation |
|---|---|---|
| `/health`, `/api/health`, `/api/health/status` | none | `main.rs:529-531` |
| `/api/auth/*` (7 routes) | none at the router; `change-password` and `verify` check the session themselves | `main.rs:532`, `api/auth.rs:59-68` |
| `/api/setup/*` (7 routes) | `setup_auth_middleware`, see R53 | `main.rs:533-539` |
| `/api/search/*` (4), `/api/tmdb/*` (12), `/api/discovery/*` and its alias `/api/discover/*` (4) | none | `main.rs:540-543`, `api/search.rs:60-63`, `api/tmdb.rs:24-35`, `api/discovery.rs:22-25` |
| `/api/ws`, `/api/kpi`, `/api/stats`, `/api/system`, `/api/accounts`, `/api/providers`, `/api/arr`, `/api/media`, `/api/downloads`, `/api/instances`, `/api/settings`, `/api/folder-source` | session cookie only; the API key is not accepted | `main.rs:510-526`, `api/auth.rs:233-245` |
| `/sabnzbd/*`, `/api/indexer/*`, `/newznab/api/*` | API key or session cookie | `main.rs:545-551`, `main.rs:558-564`, `api/auth.rs:277-299` |
| `/downloads`, `/downloads/`, every unmatched path | none; static frontend files | `main.rs:554-555`, `main.rs:570` |
| `/api/does-not-exist` | none; JSON 404 | `main.rs:569` |

- R50. [KEEP] The session middleware counts each result in the KPI counters and logs the path of a refused request (`api/auth.rs:238-244`, `api/kpi.rs:54-59`).
- R51. [FIX suspected] Search, Smart Search, TMDB and discovery routes need no login, while the UI is only rendered after login (`fe:routes/+layout.svelte:294-297`). Anyone who can reach the port can run searches that use the stored Fshare, Prowlarr, TorBox and TMDB credentials. The comment above the protected group says "no key required" (`main.rs:509`), which no longer matches the code.
- R52. [FIX suspected] CORS allows four origins written in the source, two of them LAN addresses of one deployment (`main.rs:572-578`).

### 2.6 Setup wizard

- R53. [KEEP] Reachability of `/api/setup/*`: `…/status` is always open. Every other route is open while table `app_users` is empty, and needs a session cookie from then on (`api/auth.rs:260-275`). `onboarding_complete` never closes them.
- R54. [KEEP] First run in the UI: with no user the sign-in screen becomes "Create administrator" and posts to `/api/auth/setup` (`fe:lib/components/AuthGate.svelte:16-27`). The wizard is therefore used with a session; the routes are open only between first start and that request.
- R55. [KEEP] Steps (`fe:routes/setup/+page.svelte:21-27`, `:56-90`):

| Step | Input | Route called | Writes |
|---|---|---|---|
| 0 Welcome | none | `GET /api/setup/status` on page load | nothing |
| 1 FShare | email, password | `POST /api/setup/fshare` | on success `fshare_email`, `fshare_password` (`api/setup/handlers.rs:113-116`, `:266-269`) |
| 2 Downloads | path (default `/downloads`), concurrent 1 to 10 (default 3) | none | nothing |
| 3 Integrations | Sonarr and Radarr switch, URL, key | `POST /api/setup/sonarr/test`, `/radarr/test` | nothing |
| 4 Review | none | `POST /api/setup/complete` | see R56 |

- R56. [KEEP] `POST /api/setup/complete` writes, in order: Fshare email and password again, then clears the live Fshare session; `download_directory` and `max_concurrent`; for each of Sonarr and Radarr present in the payload the four keys with `enabled=true` and `auto_import=true`, then reloads the Arr client; `jellyfin_url` and `jellyfin_api_key` if present; `onboarding_complete=true`; then the change notice (`api/setup/handlers.rs:473-616`).
- R57. [KEEP] `GET /api/setup/status` returns `{complete}` from `onboarding_complete`; a DB error reads as false (`api/setup/handlers.rs:85-88`, `db/sqlite.rs:3133-3147`).
- R58. [FIX suspected] Two tests decide "is setup done". The root layout sends the user to `/setup` when no Fshare account exists (`fe:routes/+layout.svelte:144-147`); the wizard page leaves for `/` when `onboarding_complete` is true (`fe:routes/setup/+page.svelte:29-33`). With onboarding complete and the account removed, the user is bounced back to `/` by a client-side navigation, and the layout has already returned before starting the WebSocket and status sync (`fe:routes/+layout.svelte:153-161`). This is one place that could explain updates that are "not realtime".
- R59. [FIX certain] The wizard's download settings have no effect: `complete` stores two keys that nothing reads (R9) and does not call `update_config`, create the directory or test that it is writable, unlike `PUT /api/settings/downloads` (`api/setup/handlers.rs:501-511`, `api/settings.rs:822-858`, `:895`).
- R60. [DROP] Jellyfin: `jellyfin_url` and `jellyfin_api_key` are written (`db/sqlite.rs:3218-3232`) and never read, and the wizard has no Jellyfin input (no match for "jellyfin" in `fe:lib/components/setup/SetupIntegrationsStep.svelte`), so `POST /api/setup/jellyfin/test` and the payload field are unreachable from the UI.
- R61. [FIX certain] `GET /api/setup/indexer/key` returns the stored indexer key in clear, and when the read fails for any reason, including a DB error, creates and stores a new one of 32 hex characters with no `flasharr_` prefix (`api/setup/handlers.rs:458-470`). This contradicts the note "do not auto-generate … indexer API keys" (`main.rs:220`) and the format of R25, the route is open before the administrator exists (R53), and no frontend file calls it.
- R62. [FIX certain] The setup test handlers use a client that follows redirects, with a 30 s timeout, and send the API key header to whatever URL is given (`api/setup/handlers.rs:8-13`, `:316-322`). The settings probes use a client that never follows redirects, for the stated reason that keys must not be forwarded (`main.rs:104-105`, `main.rs:412-418`).
- R63. [FIX suspected] The wizard saves Sonarr and Radarr as enabled without a probe and "even if not tested" (`api/setup/handlers.rs:527-530`, `fe:lib/stores/setup.svelte.ts:242-248`), while `PUT /api/settings/sonarr` refuses to save an enabled integration that fails the probe (`api/settings.rs:978-995`).
- R64. [FIX suspected] `POST /api/setup/fshare` always tries the host `download.fsharegroup.site` first with a 10 s timeout (`api/setup/handlers.rs:99-107`), although the config comment says that host is down and `prefer_api2` defaults to skipping it (`config.rs:49-52`, `providers/fshare/host.rs:409`). The wizard ignores `prefer_api2`.

## 3. Edge cases and error handling

- E1. [KEEP] A session cookie that is not exactly 64 hex characters is treated as absent (`api/auth.rs:374`).
- E2. [KEEP] Any DB error in an auth path answers 500 (`api/auth.rs:79`, `:128`, `:308`). Unknown username and wrong password both answer 401 and both count as a failure (`api/auth.rs:125-141`).
- E3. [KEEP] Logout answers 200 and expires the cookie even without a valid cookie (`api/auth.rs:150-164`).
- E4. [KEEP] Signing in again creates a second session; older ones stay valid until they expire. Every authenticated request performs one delete and one update on `app_sessions` (`db/sqlite.rs:2843-2858`).
- E5. [KEEP] `change-password` answers 404 if the user row is gone at update time (`api/auth.rs:203-209`).
- E6. [FIX suspected] `POST /sonarr/test` and `/radarr/test` resolve a blank or masked key from the DB only (`api/settings.rs:1802-1811`), while save also falls back to the config file (`api/settings.rs:957-969`). With the key only in `config.toml`, test answers 400 and save succeeds.
- E7. [FIX suspected] The settings probe replaces the whole URL path with the status path (`api/settings.rs:597`), so a Sonarr, Radarr or Prowlarr URL with a base path can never be reported reachable. The wizard test appends to the given URL instead (`api/setup/handlers.rs:316`).
- E8. [KEEP] Probe URL rules: scheme http or https, a host, no user or password; otherwise "Not configured" (`api/settings.rs:588-601`, `:609`).
- E9. [KEEP] `PUT /sonarr` or `/radarr` with `enabled=false` stores URL and key with no validation and no probe (`api/settings.rs:970-976`). A failed probe answers HTTP 200 with `success:false` (`api/settings.rs:989-994`).
- E10. [FIX suspected] A DB failure while saving Sonarr or Radarr is returned as 400 through `validation_error` (`api/settings.rs:1011`, `:1140`).
- E11. [FIX suspected] `PUT /downloads` has no range check: `max_concurrent` and `segments_per_download` accept 0 (`api/settings.rs:863-864`). Only the wizard slider limits the first to 1..10 (`fe:lib/components/setup/SetupDownloadsStep.svelte:38`).
- E12. [KEEP] `PUT /downloads`: directory creation or the write test failing answers 400 with the OS error text; a persistence failure answers 500 (`api/settings.rs:825-893`).
- E13. [KEEP] Metadata errors: unknown provider 404; bad key 400; provider unreachable or key rejected 502; a key is stored only after a successful probe (`api/metadata_settings.rs:53-75`, `:184-195`, `:253-263`).
- E14. [KEEP] A stored metadata key that cannot be decrypted makes `GET /metadata` answer 500 for the whole list (`api/metadata_settings.rs:104-112`, `:169-172`), and at startup leaves that provider with an empty key and an error log line (`main.rs:443-454`).
- E15. [KEEP] Key source errors: an env key that is not 64 hex characters is an error, with no fallback to the file; the key file is created with `create_new` and re-read if another process won the race (`stremio/registry.rs:53-55`, `:117-157`).
- E16. [FIX suspected] `POST /api/setup/complete` returns early on an invalid Sonarr, Radarr or Jellyfin key after the Fshare credentials and download settings are already stored, and a DB failure while saving Sonarr, Radarr or Jellyfin is only logged while the response still says success (`api/setup/handlers.rs:521-532`, `:584-597`).
- E17. [KEEP] `POST /api/setup/fshare` falls back to the web login only when the send error text contains `timed out`, `connect` or `dns`; any other send error answers "Connection failed" (`api/setup/handlers.rs:145-163`).
- E18. [FIX suspected] An unknown `/api/…` path is served the frontend `index.html`, because the JSON 404 handler is mounted only at the literal path `/api/does-not-exist` (`main.rs:569-570`).
- E19. [KEEP] `torbox_cache_timeout_secs` is clamped to 1..10 on read and on write; `qbittorrent_poll_interval_secs` is raised to at least 2 on read and on write (`api/settings.rs:1631-1638`, `:1665`, `:1586-1593`, `:1761`).

## 4. External contracts

Only what the legacy code in this area sends and parses.

| Target | Request | Success test | Citation |
|---|---|---|---|
| Fshare API (wizard) | `POST https://download.fsharegroup.site/api/user/login`, JSON `{user_email, password}`, 10 s | JSON `code == 200`; otherwise field `msg` is shown | `api/setup/handlers.rs:99-136` |
| Fshare web login (wizard fallback) | `GET https://www.fshare.vn/site/login` (browser `User-Agent`), read cookies and the `csrf-token` meta value; then `POST` the same URL, form fields `_csrf-app`, `LoginForm[email]`, `LoginForm[password]`, `LoginForm[rememberMe]=1`, with `Referer` and the cookies; 15 s, redirects not followed | 302 or 301 = accepted; 200 = rejected; other = "Unexpected" | `api/setup/handlers.rs:169-302` |
| Sonarr, Radarr | `GET <url>/api/v3/system/status`, header `X-Api-Key` | 2xx; wizard also reads `version` | `api/setup/handlers.rs:316-327`, `api/settings.rs:621-628` |
| Prowlarr | `GET /api/v1/system/status`, header `X-Api-Key` | 2xx | `api/settings.rs:659-663` |
| Jellyfin | `GET <url>/System/Info`, header `X-Emby-Token` | 2xx; reads `Version` | `api/setup/handlers.rs:417-428` |
| TMDB | `GET https://api.themoviedb.org/3/configuration?api_key=<key>` | 2xx | `api/metadata_settings.rs:11`, `:243-246` |
| TVDB | `POST https://api4.thetvdb.com/v4/login`, JSON `{apikey}` | 2xx | `api/metadata_settings.rs:12`, `:247-250` |
| TorBox, qBittorrent | through `TorBoxClient::test_connection`, `TorBoxClient::profile`, `QBittorrentClient::test_connection` | see `torrent-debrid.md` | `api/settings.rs:1386-1391`, `:1427-1432`, `:1520-1525` |

Timeouts: wizard client 30 s, redirects followed (`api/setup/handlers.rs:8-13`); settings probe client 5 s, redirects never followed (`main.rs:412-418`), plus a 5 s outer timeout (`api/settings.rs:621-622`). No retry and no rate limit exists in this area.

## 5. Data

### 5.1 Tables and files

- `settings(key TEXT PRIMARY KEY, value TEXT, updated_at INTEGER)` (`db/sqlite.rs:495-502`). Access: `save_setting`, `save_settings` (one immediate transaction), `get_setting`, `delete_setting`, plus fixed-key helpers (`db/sqlite.rs:3064-3265`). `get_all_settings` has no caller (`db/sqlite.rs:3103`). Only `fshare_session` is ever deleted; other keys are cleared by writing an empty string.
- `app_users(id, username UNIQUE NOCASE, password_hash, created_at, updated_at)` and `app_sessions(token_hash PRIMARY KEY, user_id → app_users ON DELETE CASCADE, expires_at, created_at, last_seen_at)` with an index on `expires_at` (`db/sqlite.rs:717-735`).
- `qbit_instances`, row `default` (`api/settings.rs:1702-1740`); seeded once from the `qbittorrent_*` keys when the table is empty (`db/sqlite.rs:648-713`).
- Files: `<appdata>/config/config.toml` (plaintext, rewritten by R12), `<appdata>/data/stremio-addon.key` (secret: encryption key, hex, mode 0600).

### 5.2 Keys in table `settings`

All values are strings. "Secret, plaintext" = stored unencrypted in `settings.value`.

| Key | Type, default | Written by / read by | Secret |
|---|---|---|---|
| `onboarding_complete` | `"true"` or absent (= false) | wizard complete / `GET /api/setup/status` (`db/sqlite.rs:3133-3160`) | no |
| `fshare_email` | text; falls back to config `fshare.email` | wizard, `/api/accounts` / Fshare handler (`providers/fshare/host.rs:208`, `providers/fshare/accounts.rs:60`) | no (personal data) |
| `fshare_password` | text; falls back to config `fshare.password` | same / `providers/fshare/host.rs:209` | secret, plaintext |
| `fshare_rank`, `fshare_valid_until` | text; integer seconds, default 0 | Fshare handler and accounts / `GET /api/accounts` (`providers/fshare/accounts.rs:76-88`) | no |
| `fshare_session` | JSON session object | Fshare handler (`providers/fshare/host.rs:1132-1149`) | secret (session token), plaintext |
| `fshare_web_session` | JSON web-login session | Fshare handler (`providers/fshare/host.rs:458`, `:915`, `:938`) | secret (session cookies), plaintext |
| `download_directory`, `max_concurrent`, `segments_per_download` | path; integers | wizard, `PUT /api/settings/downloads` / never read (R9) | no |
| `sonarr_url`, `radarr_url` | URL; config fallback, else shown as `http://localhost:8989` / `:7878` | settings, wizard / R8 | no |
| `sonarr_api_key`, `radarr_api_key` | text; config fallback | same | secret, plaintext |
| `sonarr_enabled`, `radarr_enabled` | bool; config fallback, else false | same | no |
| `sonarr_auto_import`, `radarr_auto_import` | bool; config fallback, else true | same | no |
| `sonarr_quality_profile_id`, `radarr_quality_profile_id` | integer, default 1 | never written / `services/discovery_service.rs:70`, `:96`, `arr/artifact_manager.rs:126`, `:228`, `api/indexer.rs:1032`, `:1132` | no |
| `jellyfin_url` | URL | wizard / never read (R60) | no |
| `jellyfin_api_key` | text | wizard / never read | secret, plaintext |
| `indexer_api_key` | text; absent = emulation refuses every key | R24, R25, R61 / `api/auth.rs:250` | secret, plaintext |
| `prowlarr_enabled` | bool, false | `PUT /api/settings/prowlarr` / search (`api/search.rs:924`, `api/smart_search.rs:356`) | no |
| `prowlarr_url` | URL, `http://localhost:9696` | same / `api/search.rs:1972`, `sources/torrent.rs:67`, `torrent/normalize.rs:85` | no |
| `prowlarr_api_key` | text | same / `api/search.rs:1978`, `sources/torrent.rs:73`, `torrent/normalize.rs:91` | secret, plaintext |
| `prowlarr_categories` | text, empty | same / `api/search.rs:1997` | no |
| `prowlarr_limit` | integer; saved as 50 when omitted | same / `api/search.rs:1987` | no |
| `torbox_enabled` | bool, false | `PUT`/`DELETE /api/settings/torbox` / `api/settings.rs:1626`, `sources/torbox.rs:452` | no |
| `torbox_base_url` | always the fixed constant | same / R29 | no |
| `torbox_api_key` | text | same / `api/settings.rs:1620`, `sources/torbox.rs:456` | secret, plaintext |
| `torbox_cache_timeout_secs` | integer, 3, clamp 1..10 | same / `api/settings.rs:1633` | no |
| `torbox_show_cached_as_source` | bool, true | same / `api/settings.rs:1641` | no |
| `qbittorrent_enabled`, `_url`, `_username`, `_category`, `_save_path`, `_poll_interval_secs` | false; `http://localhost:8080`; `admin`; none; none; 5 (min 2) | `PUT /api/settings/qbittorrent` / `main.rs:332-365`, `api/settings.rs:1559-1593` | no |
| `qbittorrent_password` | text, empty | same; also copied to `qbit_instances.password` | secret, plaintext (two places) |
| `torrent_search_generation` | millisecond timestamp | R27 | no |
| `metadata_tmdb_api_key_encrypted`, `metadata_tvdb_api_key_encrypted` | hex ciphertext; absent = use fallback (R10) | `PUT /api/settings/metadata/:provider` / R10, R31 | secret, encrypted (R33) |
| `speedtest_tracker_url` | URL; default is a URL written in the source (`api/health.rs:303`); empty or `disabled` turns the check off | never written / `api/health.rs:320-325` | no (may be a private URL) |
| `folder_sources_gist_url`, `folder_sources_imported_list` | URL; text list | `/api/folder-source` (`providers/fshare/folder.rs:257`, `:520`) / `providers/fshare/folder.rs:212-218`, `providers/fshare/folder_cache.rs:364-370` | no (may be a private URL) |

### 5.3 Config-file keys (`config.toml`)

| Key | Default | Used by | Secret |
|---|---|---|---|
| `server.host` | `0.0.0.0` | display only (R5) | no |
| `server.port` | 8484 | listener (`main.rs:628`) | no |
| `downloads.directory` | `/downloads` | download directory at startup (`main.rs:236`) | no |
| `downloads.max_concurrent` | 3 | orchestrator (`main.rs:234`) | no |
| `downloads.segments_per_download` | 4 | orchestrator (`main.rs:235`) | no |
| `downloads.symlink_real_base` | env `FLASHARR_SYMLINK_REAL_BASE`, else none | symlink base and shared download directory (`main.rs:241-288`) | no |
| `fshare.email` | empty | fallback when the DB has none (`providers/fshare/host.rs:218`, `providers/fshare/accounts.rs:64`) | no (personal data) |
| `fshare.password` | empty | same (`providers/fshare/host.rs:218`) | secret, plaintext in the file |
| `fshare.session_id` | none | nothing (R7) | secret if set |
| `fshare.prefer_api2` | env `FSHARE_PREFER_API2`, else true | Fshare login path (`providers/fshare/host.rs:409`) | no |
| `sonarr.*`, `radarr.*`: `enabled`, `url`, `auto_import` | section absent | fallback for the DB keys (R8) | no |
| `sonarr.api_key`, `radarr.api_key` | section absent | same | secret, plaintext in the file |
| `indexer.enabled`, `indexer.api_key` | true, empty | nothing (R6) | the key is a secret if set |
| `external.tmdb_api_key`, `external.tvdb_api_key` | env `TMDB_API_KEY`, `TVDB_API_KEY`, else empty | fallback metadata keys (R10) | secret, plaintext in the file |
| `external.tmdb_cache_ttl_secs`, `external.fshare_cache_ttl_secs` | 3600, 300 | nothing (R7) | no |

### 5.4 Environment variables

| Name | Default | Used by | Secret |
|---|---|---|---|
| `FLASHARR_APPDATA_DIR` | `./appData` | R1, R14 | no |
| `FLASHARR_SYMLINK_REAL_BASE` | none | `config.rs:108`, `main.rs:242`, `downloader/config.rs:66` | no |
| `FLASHARR_COOKIE_SECURE` | unset; only the exact value `true` counts | cookie `Secure` flag (`api/auth.rs:353`) | no |
| `FLASHARR_ADDON_CONFIG_KEY` | unset = use the key file | encryption key, 64 hex characters (`stremio/registry.rs:53`) | secret, environment only |
| `FLASHARR_ALLOW_PUBLIC_QBIT_HOSTS` | unset; only `true` counts | allows non-private qBittorrent hosts (`api/qbittorrent.rs:507-512`) | no |
| `FLASHARR_HOST` | `flasharr` | value matched against column `downloads.host` in `GET /api/media/history` (`api/media.rs:336`, `db/sqlite.rs:1259`) | no |
| `FSHARE_PREFER_API2` | true | default of `fshare.prefer_api2` (`config.rs:55-61`) | no |
| `TMDB_API_KEY` | empty | `config.rs:36`, `constants.rs:3`, `api/metadata_settings.rs:268` | secret, environment only |
| `TVDB_API_KEY` | empty | `config.rs:37`, `api/metadata_settings.rs:269` | secret, environment only |
| `RUST_LOG` | `flasharr=debug,tower_http=debug` | log filter (`main.rs:181`) | no |
| `FLASHARR_*` (any other) | none | figment layer, without effect on nested keys (R4) | no |
| `BUILD_DATE` | unset | compile time only, shown by `GET /api/system/version` (`api/system.rs:80`) | no |
| `PUID`, `PGID`, `UMASK`, `FLASHARR_RUN_AS_ROOT`, `TZ` | set in compose | container entrypoint only, not read by the backend (`repo:docker-compose.yml:23-31`) | no |

## 6. Open questions

1. Should search, TMDB and discovery routes stay open (R51)? Chosen answer: require the session, as for every other UI route, because the UI is not shown before login and these routes spend provider credentials. `/health` and `/api/health` stay open for the container health check (`repo:docker-compose.yml:45`).
2. Which secrets must be encrypted? Legacy encrypts only the two metadata keys; every other secret in 5.2 is plaintext. Chosen answer: treat every row marked secret the same way, since task M0-7 record 0006 already asks for encrypted secrets; a migration must be able to read the plaintext rows.
3. Must the legacy ciphertext stay readable? Chosen answer: yes. Reading existing rows needs the same key source (R33) and the same framing (scope, zero byte, value), otherwise stored TMDB and TVDB keys are lost at upgrade.
4. Should DB download settings be loaded at startup (R9)? Chosen answer: yes, with the DB overriding the file as it does for Sonarr and Radarr, because the API tells the user the settings were saved.
5. Which address identifies a login client (R48), and when is `X-Forwarded-Proto` trusted (R39)? Chosen answer: the socket peer address unless a trusted-proxy setting exists; legacy has no such setting, so forwarded headers are trusted from anyone.
6. Which Argon2 variant and cost are in use? Not determinable from legacy code, which only calls `Argon2::default()` of crate `argon2` 0.5. Chosen answer: keep verifying the stored PHC strings as they are, since each carries its own parameters; I did not verify the crate defaults.
7. Timing: the API key is compared with `==` (`api/auth.rs:253`) and an unknown username returns before any hashing (`api/auth.rs:125-132`). Chosen answer: low priority for a single-administrator LAN application; record as a hardening item, not a bug.
8. Is `sonarr_quality_profile_id` / `radarr_quality_profile_id` meant to be set by the user? No code writes it. Chosen answer: treat it as an unset legacy knob with default 1 and let `placement-import.md` and `emulation.md` decide whether it survives.
9. There is no route to delete a stored metadata key, to remove the administrator, or to reset a forgotten password. Chosen answer: record as gaps; not a legacy behaviour to port.
10. Is the hard-coded speedtest URL (`api/health.rs:303`) still wanted? Chosen answer: drop the default and keep the check off unless a URL is configured, because the default points at one deployment.

## Appendix: tests

Not run (read-only task). Counts are `#[test]` plus `#[tokio::test]` attributes per file.

| File | Count | Covers |
|---|---|---|
| `api/auth.rs` | 4 | credential validation; password update deletes sessions; cookie attributes; only one initial user can be created (`api/auth.rs:439-498`) |
| `api/settings.rs` | 16 | TorBox profile response has no key (1); indexer key generation, storage and format (1); integration messages, probe path and header, malformed URLs, non-success and disabled, no config in the status JSON (5); API key format (1); masked-secret resolution (1); masking of non-ASCII text (1); Stremio logo, manifest text, no URL leak, encrypted import, duplicate import (5); TorBox base URL is fixed (1) (`api/settings.rs:1883-2230`) |
| `api/metadata_settings.rs` | 2 | provider allow-list and key validation; masking (`api/metadata_settings.rs:288-306`) |
| `stremio/registry.rs` | 6 | 5 on the encryption used by R33: round trip, tamper and wrong key, key format, scoped secrets, key file persisted and reused; 1 on add-on capabilities (`stremio/registry.rs:192` onward) |
| `config.rs`, `api/setup/handlers.rs`, `api/setup/mod.rs` | 0 | nothing |

Not covered by any test: config loading and precedence, the three auth middlewares and the route table, login throttling, session expiry and idle timeout, every settings handler end to end, and the whole setup wizard.
