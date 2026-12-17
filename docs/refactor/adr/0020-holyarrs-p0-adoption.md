# 0020. HolyArrs P0 Feature Adoption (v3.1)

## Context
Following the v3.0.0 competitive architecture teardown (`.codemaps/HOLYARRS_COMPETITIVE_SCAN.md`), six P0 capabilities close high-ROI user-facing gaps while preserving Flasharr's single-binary embedded downloader, zero-poll `/api/ws` contract, 5-route `PUBLIC_ROUTES` security boundary, and hexagonal 5-crate DAG:

- **P0.1:** Native BitTorrent seeding lifecycle (`seed_ratio_limit`, `seed_time_minutes`) and post-seed staging folder cleanup.
- **P0.2:** Outbound user push notifications (`discord`, `telegram`, `ntfy`, `webhook`) driven off `EventBus`.
- **P0.3:** Explainable release verdicts ("Why Chosen / Why Rejected") in interactive search and 1-click TRaSH Guides custom-format sync.
- **P0.4:** Actionable System Doctor (`GET /api/system/doctor`) inspecting `st_dev` hardlink topology, SQLite WAL filesystem safety, permissions, capacity, and live provider health.
- **P0.5:** External watchlist auto-sync (`outside_lists`: `tmdb_list`, `trakt_list`, `mdblist`) and scoped HMAC `.ics` calendar feed (`GET /api/discovery/calendar.ics`).
- **P0.6:** Privacy-enhanced hover/hero trailer previews (`GET /api/discovery/trailer/:kind/:id`), streaming-service & origin-country discovery filters, and `"Finish the Collection"` shelf.

## Decisions

1. **Additive `AlertNotifier` Port (`core/src/ports/alerts.rs`):**
   - Added under ADR-0008's new-port rule with `FakeAlertNotifier` in `core/src/testing/alerts.rs`.
   - `ProviderHealth::check()` on push-alert plugin instances validates credentials/endpoint configuration silently without sending chat messages so the 60-second `HealthMonitor` loop never spams user channels; explicit test delivery uses `POST /api/alerts/:id/test`.

2. **Port Struct Field Additions (permitted by ADR-0008):**
   - `DiscoverQuery`: `watch_providers: Vec<u32>`, `watch_region: Option<String>`, `origin_country: Option<String>`, `year_from: Option<u16>`, `year_to: Option<u16>`, `min_rating: Option<f32>`.
   - `MediaDetails`: `trailer_youtube_key: Option<String>`.
   - `MetadataProvider::trailer_key(&self, media: &MediaRef)` defaulted method returning `Ok(None)` so existing fakes and TVDB require zero signature changes while `TmdbProvider` resolves `/movie/{id}/videos` and `/tv/{id}/videos` through `MetadataCache` without altering existing `details` cache keys.

3. **Scoped Calendar `.ics` Token (`B-SEC-09` & `PUBLIC_ROUTES` preserved):**
   - `PUBLIC_ROUTES` retains its exact 5 entries.
   - `GET /api/discovery/calendar.ics` stays behind `require_session`, which additionally accepts a constant-time verified HMAC-SHA256 `?token=<cal_hmac>` derived from `SecretKey` **only** when the request method is `GET` and exact path is `/api/discovery/calendar.ics`. Calling `/api/discovery/calendar.ics` without a session or valid scoped token returns `401 session_required`, and general API keys in query strings remain rejected everywhere.

4. **Rollback-Safe `OutsideListsSettings` Section:**
   - Persists `tmdb_list`, `trakt_list`, and `mdblist` watchlist subscriptions inside the `STRICT` `settings` table (`section = "outside_lists"`), keeping `schema_migrations` forward- and backward-compatible with v3.0.0 databases while automatically publishing `SettingsChanged { section: "outside_lists" }` over `/api/ws`.
