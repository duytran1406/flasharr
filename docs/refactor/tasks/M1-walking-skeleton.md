# M1. Walking skeleton

**Goal:** the thinnest complete system: domain types, traits with fakes, a store, settings and secrets, login and setup, the event stream, typed API, and the frontend shell talking to it.

**Exit criteria, on staging:**
- You run the setup wizard, log in, change a setting, restart the container, and the setting is still there.
- The browser holds one open WebSocket and reconnects after a restart.
- Every route except the public list returns 401 without a session; a test proves it.
- The CI commands pass locally (and in GitHub Actions once the branch is pushed); no backend file is over 500 lines.
- Every M1 scenario in `ACCEPTANCE.md`, parts A and B, passes.

| ID | Task | Tier | Depends on |
|---|---|---|---|
| M1-0 | Kickoff: check task blocks against specs and ADRs | Top | M0 |
| M1-1 | Domain types | Top | M1-0 |
| M1-2 | Ports and fakes | Top | M1-1 |
| M1-3 | Store: pool, access helper, migrator, schema 0001 | Mid | M1-2 |
| M1-4 | Settings and secrets | Mid | M1-3 |
| M1-5 | Auth and setup | Mid | M1-3 |
| M1-6 | HTTP shell and error type | Mid | M1-2 |
| M1-7 | Event bus and event stream | Mid | M1-6 |
| M1-8 | API types to TypeScript | Mid | M1-6 |
| M1-9 | Frontend foundations | Mid | M1-8 |
| M1-10 | Frontend: login, setup and settings on the new API | Mid | M1-9, M1-4, M1-5, M1-12 |
| M1-11 | Staging check | Cheap, main session | all |
| M1-12 | Plugin registry and instance settings | Mid | M1-4, M1-6 |

After M1-2 the traits are frozen and the adapter lane (tasks marked so in M3, M4 and M5) may start.

---

### M1-1. Domain types
- **Read:** ARCHITECTURE section 3; `specs/acquisition.md`; `specs/search.md` (intents and candidate fields only).
- **Create:** `core/src/domain/{mod,media,locator,acquisition,plan,event,error}.rs` and `core/src/domain/release/{mod,model}.rs` (types only; parsing arrives in M3-2).
- **Do:**
  - `AcquisitionState` and `AcquisitionEvent` enums and `transition()`. Write the transition table as a test that lists every allowed pair and asserts every other pair is rejected.
  - Use the mapping of the 11 legacy states in `specs/acquisition.md` section 2.1; it already exists.
  - `CoreError` with the classes in ARCHITECTURE section 3.
  - Identifier newtypes (`AcquisitionId`, `SourceId`, `ProviderId`, `ClientId`, `InfoHash`). `InfoHash` validates and normalizes; port the rules from `backend-legacy/src/torrent/info_hash.rs` with its 5 tests.
  - All types derive what the store and API need (`Serialize`, `Deserialize`, `Clone`, `Debug`, `PartialEq`).
- **Do not:** add any behaviour beyond `transition()` and constructors.

### M1-2. Ports and fakes
- **Read:** ARCHITECTURE sections 4 and 5; `adr/0007`.
- **Create:** `core/src/ports/{mod,search,cache,resolver,client,metadata,library,health,repos,catalog,events,fileops,clock}.rs`; `core/src/testing/{mod,fake_*.rs}`.
- **Do:** one trait per file with doc comments that state the contract: what each error class means for that method, whether it may block, whether it is idempotent. One in-memory fake per trait, scriptable (queue a result or an error for the next call) and recording its calls.
- **Tests:** each fake has a test showing scripting and recording.
- **Done when:** the main session has reviewed the traits against the specs and recorded the frozen signatures in `adr/0008-ports.md` (decision D10: no user review). After that a change needs a new decision record.

### M1-3. Store: pool, access helper, migrator, schema 0001
- **Read:** ARCHITECTURE section 10; `adr/0002`; AUDIT R12, R13.
- **Create:** `store/src/{lib,pool,access,migrate,error}.rs`, `store/migrations/0001_init.sql`.
- **Do:** WAL mode and foreign keys on. `Store::run(|conn| ...)` and `Store::tx(|tx| ...)` run the closure on a blocking thread and map errors to `CoreError`. The migrator applies numbered files in order inside a transaction and records them. Schema 0001: `users`, `sessions`, `settings`, `secrets`, `plugin_instances` (no `api_keys`: the API key is a secret, `adr/0008`). Implement the store ports of `core/src/ports/repos.rs` for these tables.
- **Tests:** migrate from empty; migrate twice is a no-op; a failing migration rolls back; a migration test that fails if a file is edited after release (store a checksum per applied migration).

### M1-4. Settings and secrets
- **Read:** `adr/0006`; `specs/settings-auth.md`; legacy `stremio/registry.rs:60-135` for the AES-GCM code.
- **Create:** `core/src/app/settings/{mod,service,sections}.rs`; `store/src/repos/{settings,secrets}.rs`; `store/src/crypto.rs`.
- **Do:** a settings section is a serde struct with a name, defaults and validation. `SettingsService::get::<S>()`, `set::<S>()`, and `subscribe(section)` for change notifications. Secrets are written with `SecretStore::put(scope, name, value)` and encrypted with AES-256-GCM; the key comes from `FLASHARR_SECRET_KEY` or a key file created in the data directory with owner-only permissions. Reading a secret is possible only inside the backend; the API exposes `is_set`.
- **Tests:** round trip; wrong key fails cleanly; change notification fires once per write; validation rejects bad values with a field-level error.
- **Fresh start:** nothing is migrated, so the legacy ciphertext format (`specs/settings-auth.md` R33 and open question 3) need not stay readable. Use the legacy code only as a reference for the AES-GCM calls.
- **Do not:** log a secret or include one in an error message.
- **Must pass** (`ACCEPTANCE.md` part B): B-SEC-04.

### M1-5. Auth and setup
- **Read:** `specs/settings-auth.md`; AUDIT R6, R8; legacy `api/auth.rs`, `api/setup/*`.
- **Create:** `core/src/app/auth/{mod,service,password,session,throttle}.rs`; `store/src/repos/{users,sessions,api_keys}.rs`.
- **Do:** port the behaviour in the spec: argon2 password hashing, random session token stored hashed, `HttpOnly; SameSite=Lax` cookie, login throttling. Fix as the spec marks: compare API keys in constant time; throttle by socket address unless a trusted-proxy list is configured; setup endpoints are public only while no user exists, with no rule based on path suffix.
- **Tests:** login success and failure; throttle; session expiry; setup closes after the first user.
- **Must pass** (`ACCEPTANCE.md` part B): B-SEC-02, B-SEC-08, B-SEC-09, B-SEC-18.

### M1-6. HTTP shell and error type
- **Read:** ARCHITECTURE sections 9 and 13; `adr/0005`.
- **Change:** `server/src/{main,config,lib}.rs`, `server/src/http/mod.rs`, `server/src/http/routes/{mod,health}.rs` (they exist since M0-2). **Create:** `server/src/bootstrap/{mod,wiring,tasks}.rs`, `server/src/http/{error,auth_layer,static_files}.rs`, `server/src/http/routes/{auth,setup,settings,capabilities}.rs`.
- **Do:** `ApiError` implements `IntoResponse` with the one error shape and maps every `CoreError` class to a status. The router applies the session layer to everything; public routes are an explicit list in one place. CORS origins come from configuration, default none. `TaskSupervisor` in `bootstrap/tasks.rs` is the only place background tasks are spawned; it hands each a shutdown token and logs exits. Graceful shutdown on SIGTERM. Serves the frontend build with an `index.html` fallback, path from configuration.
- **Tests:** a test walks every registered route and asserts 401 without a session unless the route is on the public list; error-shape test per `CoreError` class.
- **Must pass** (`ACCEPTANCE.md` part B): B-RT-14, B-SEC-10, B-SEC-14.

### M1-7. Event bus and WebSocket feed
- **Read:** ARCHITECTURE section 8; `adr/0003`.
- **Create:** `core/src/app/events/{mod,bus,ring}.rs`; `server/src/http/ws/{mod,session,protocol}.rs`.
- **Do:**
  - `EventBus::publish(topic, event)` assigns a sequence number and keeps the last N events per topic in a ring. `subscribe(topic, after)` returns a replay of what is still in the ring followed by live events, or signals a gap.
  - `GET /api/ws` upgrades to a WebSocket after checking the session and the `Origin` header.
  - `protocol.rs` holds the typed client and server messages of ARCHITECTURE section 8, exported to TypeScript like the other DTOs.
  - `session.rs` runs one socket: handles `subscribe` and `unsubscribe`, batches events per topic into one frame per tick, sends `resync` on a gap or when the socket's bounded queue overflows, and pings every 15 seconds.
- **Tests:** ordering; replay; gap; batching (many changes to one item within a tick give one entry); a slow socket does not block publishers and is told to resync; an upgrade without a session or with a foreign `Origin` is refused.
- **Must pass** (`ACCEPTANCE.md` part B): B-RT-01, B-RT-02, B-RT-03.

### M1-8. API types to TypeScript
- **Read:** `adr/0004`.
- **Create:** `server/src/http/dto/{mod,common,auth,settings,capabilities}.rs`; `scripts/generate-api-types.sh`; the generated files in `frontend/src/lib/api/generated/`.
- **Do:** every request and response type derives `ts_rs::TS` with `#[ts(export)]`; `u64` and `i64` fields carry `#[ts(type = "number")]` (`adr/0004`). The script runs the server crate's tests with `TS_RS_EXPORT_DIR` pointing at `frontend/src/lib/api/generated/`. CI runs the script and fails if `git diff` shows a change.
- **Verify:** change a field name in a DTO, run the check, see it fail; revert.

### M1-9. Frontend foundations
- **Read:** ARCHITECTURE section 11; AUDIT R18, R19, R22, R24.
- **Create:** `frontend/src/lib/api/{client,errors,socket}.ts`, `frontend/src/lib/utils/format.ts`, `eslint.config.js`, `.prettierrc`, `vitest.config.ts`. **Change:** `frontend/package.json`, CI.
- **Do:**
  - `client.ts`: typed `get`, `post`, `put`, `patch`, `del` using the generated types; parses the error shape into an `ApiError` class; on 401 redirects to login once.
  - `socket.ts`: one WebSocket client with reference-counted topic subscriptions, reconnection with backoff, resubscription with the last sequence number per topic, and a `resync` callback per topic. Tested against a fake socket.
  - `format.ts`: one set of byte, speed and duration formatters. First write tests recording what the six existing formatters return for 0, 1023, 1024, 1.5 GB, undefined and a negative number (locations in AUDIT R22). Where outputs differ, keep the variant as a named option and list the differences in the report.
  - Add dev dependencies `eslint`, `eslint-plugin-svelte`, `typescript-eslint`, `prettier`, `prettier-plugin-svelte`, `vitest`. No repo-wide reformat in this task.
  - Delete `components/StatCard.svelte`, `components/HeroSpeed.svelte` and the barrel `components/index.ts` after moving its one importer to direct imports.
- **Verify:** `npm run check`, `npm run lint`, `npm test`, `npm run build`.
- **Must pass** (`ACCEPTANCE.md` part B): B-RT-07, B-RT-08.

### M1-10. Frontend: login, setup and settings on the new API
- **Read:** `specs/api-frontend-map.md`; `specs/settings-auth.md`.
- **Change:** `lib/stores/auth.svelte.ts`, `lib/stores/setup.svelte.ts`, `lib/stores/settings.ts` (rewrite as `settings.svelte.ts`), `lib/components/setup/*`, `routes/setup/*`, `routes/+layout.svelte`, `routes/settings/+page.svelte`.
- **Create:** `lib/components/settings/tabs/{General,Accounts,Integrations}Tab.svelte`, `lib/components/settings/PluginInstanceForm.svelte`, `lib/stores/plugins.svelte.ts`, `lib/stores/capabilities.svelte.ts`, `lib/components/ui/NotInThisBuild.svelte`.
- **Do:** the settings page becomes a tab switcher under 200 lines; General, Accounts and Integrations tabs work on the new API; the other tabs render `NotInThisBuild` until their slice. The Integrations tab lists plugin types and instances from the M1-12 endpoints and edits them with one generic form driven by the settings schema. It replaces the three near-identical Sonarr, Radarr and Prowlarr form groups (AUDIT R21) and `components/settings/IntegrationCards.svelte`; a plugin appears there as soon as its adapter is registered, with no frontend change. Every page whose feature is missing from `GET /api/capabilities` renders `NotInThisBuild` in place of calling the old endpoints. Remove `lib/stores/websocket.ts` consumers from the layout and use `lib/api/socket.ts`.
- **Verify:** on a local run, setup, login, logout, change password, change a general setting.
- **Must pass** (`ACCEPTANCE.md` part B): B-RT-09.

### M1-11. Staging check
- **Main session.** Deploy with `deploy.sh --staging`. Run the M1 scenarios in `ACCEPTANCE.md` with `curl` and a browser session. Record results in `docs/refactor/RESULTS.md` under M1.
- **Seed credentials (decision D12).** Write `seed-staging.sh` next to `deploy.sh`. It runs on LXC 112, reads the credentials production holds (its env files, and the settings in its database opened read-only) and writes them into staging through staging's own settings API. It must not print, log or copy the values anywhere else, and must not write to anything under `/opt/flasharr` or `/mnt/appdata/flasharr`. Run it again whenever a milestone adds a plugin that needs a credential.
- **Known risk:** on 2026-11-11 this session's permission check refused a read of the production database (evidence file). If it refuses the seed script too, do not work around it: record it in `RESULTS.md` and ask the user, because D12 is their decision. M1 itself needs no provider credentials.

### M1-12. Plugin registry and instance settings
- **Read:** `adr/0007`; ARCHITECTURE section 5.
- **Create:** `core/src/app/registry.rs`, `core/src/app/plugins/{mod,descriptor,service}.rs`, `store/src/repos/plugin_instances.rs`, `server/src/http/routes/plugins.rs`, DTOs.
- **Do:**
  - A plugin descriptor names a plugin type, the ports it provides, its settings schema (field name, kind, required, secret or not) and a factory that builds an instance from settings and secrets.
  - `Registry` keeps the live instances behind each port and rebuilds only the affected instances when one changes. It publishes on topic `provider`.
  - Endpoints: list plugin types with their schema; list, create, update and delete instances; test an instance (calls `ProviderHealth`).
  - Register one built-in test plugin behind a debug flag so the endpoints and the form can be exercised before the first real adapter exists.
- **Tests:** create and test an instance; an update rebuilds only that instance; secret fields are never returned, only "set" or "not set"; deleting an instance removes its secrets.
- **Later adapters** add a descriptor and one registration line in `server/src/bootstrap/wiring.rs`, and nothing else outside their folder.
- **Must pass** (`ACCEPTANCE.md` part B): B-RT-10, B-OTH-01.

