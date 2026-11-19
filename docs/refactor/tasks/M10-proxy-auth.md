# M10. Proxy-auth (Authelia) bridge

**Goal:** an operator behind an identity-aware reverse proxy (Authelia,
Authentik, Cloudflare Access, OAuth2-Proxy) signs in once at the edge and
Flasharr honours that identity, while the local password path stays available
as a fallback and no untrusted peer can forge the header.

**Design:** `docs/refactor/adr/0015-proxy-auth-bridge.md`. Pre-seeded users
only — no auto-provisioning.

**Depends on:** M8 cutover complete (production runs the new backend; the
legacy code is gone, so there is only one auth layer to reason about).

## Exit criteria

- `FLASHARR_AUTH_HEADER=Remote-User` + a trusted-proxy address makes a
  browser behind the proxy land inside the app without seeing `AuthGate`.
- The same browser, hitting the same Flasharr directly (bypassing the proxy),
  still sees `AuthGate` unless it holds a session cookie.
- An untrusted peer sending `Remote-User: admin` gets a warn-log line and is
  treated as unauthenticated.
- An unknown username in a trusted header falls through to the cookie/login
  path; it does not create a user row.
- `/api/setup/status` answers `setup_needed: false` when `AUTH_HEADER` is
  configured, even with an empty user table.
- `/api/capabilities` reports `proxy_auth: true` when configured.
- A proxy-provisioned user cannot log in through `/api/auth/login` or change
  its password through `/api/auth/password` (sentinel `$proxy$` hash).
- The router-walk test still passes: every non-public route accepts a session
  **or** a proxy-header authentication.
- ADR 0015 test plan: all six items green.

| ID | Task | Tier | Depends on |
|---|---|---|---|
| M10-0 | Kickoff | Top | M8 |
| M10-1 | Config: `FLASHARR_AUTH_HEADER` env var + startup validation | Cheap | M10-0 |
| M10-2 | Core: sentinel `$proxy$` password hash; `verify` rejects it | Cheap | M10-0 |
| M10-3 | Core: `AuthService::find_by_username_for_proxy` returning user id or None | Cheap | M10-2 |
| M10-4 | Server: `proxy_auth` middleware ahead of `require_session`; trust gate via `ClientOptions::trusts` | Top | M10-1, M10-3 |
| M10-5 | Server: setup-status `setup_needed` formula updated; `capabilities` gains `proxy_auth` flag | Cheap | M10-1 |
| M10-6 | Server: CLI `flasharr user provision <username>` for pre-seeding proxy users | Mid | M10-2 |
| M10-7 | Router-walk test extended to accept proxy-header auth alongside cookie | Cheap | M10-4 |
| M10-8 | Frontend: settings page hides password form when `capabilities.proxy_auth`; logout copy "Signed in via proxy" | Cheap | M10-5 |
| M10-9 | Install guide section: Authelia + Traefik example, Authentik + Caddy example, CF Access note | Mid | M10-6 |
| M10-10 | Staging acceptance: scripted run exercises all six ADR test-plan items | Top | M10-4..M10-8 |

---

### M10-1. Config: `FLASHARR_AUTH_HEADER`

- New constant `AUTH_HEADER_VAR = "FLASHARR_AUTH_HEADER"` in `config.rs`.
- `ServerConfig` gains `auth_header: Option<HeaderName>`.
- `from_env` fails with a typed error when `AUTH_HEADER` is set but
  `TRUSTED_PROXIES` is empty — the header would always be ignored and that
  is almost always a misconfiguration the operator wants to know about at
  startup, not at first request.
- `ClientOptions` gains `auth_header: Option<HeaderName>`, plumbed from
  `ServerConfig` in `bootstrap/wiring.rs`.

### M10-2. Sentinel `$proxy$` password hash

- `password.rs` adds `const PROXY_SENTINEL: &str = "$proxy$"` and
  `is_proxy_hash(hash) -> bool`.
- `verify(candidate, hash)` short-circuits to `false` when `is_proxy_hash`.
- `hash` and `check_password` do not produce the sentinel; only provisioning
  does.
- Migration: none — the sentinel is a string shape `password_hash` already
  accepts.

### M10-3. `find_by_username_for_proxy`

- New method on `AuthService`: looks up by username, returns
  `Option<(i64, bool)>` — id and `is_proxy_only` (whether the row has the
  sentinel hash). Does not start a session; the middleware decides that.
- Info-log on miss: `proxy user not provisioned: <username>` (length only if
  the operator later redacts further).

### M10-4. `proxy_auth` middleware

- Inserted as a layer ahead of `require_session`.
- Reads `auth_header` from `ClientOptions`. When not configured, no-op.
- When configured:
  1. If peer not trusted → skip (do not even read the header).
  2. Read header; absent/empty → skip.
  3. Trusted + header present → look up user. Hit → insert `SessionUser` in
     extensions, start a session, set the cookie on the response (via a
     response-mapper layer so the cookie rides along with whatever the
     handler returned). Miss → info-log, skip to cookie path.
- Response-mapper writes `Set-Cookie` only when a new session was started
  this request (so repeat requests don't churn cookies).

### M10-5. setup-status and capabilities

- `GET /api/setup/status` body gains no new fields; the server-side formula
  is `(count == 0) && !proxy_auth_configured`.
- `CapabilitiesResponse` gains `proxy_auth: bool`. The DTO change regenerates
  the frontend types via `scripts/generate-api-types.sh`.

### M10-6. CLI `user provision`

- `flasharr user provision <username>` — creates a row with the sentinel hash
  if none exists, exits non-zero if the username is taken. Reuses the
  existing `UserRepo` so the binary can run against a live `appData/` dir
  while the server is stopped, or against a copy.
- Matching `flasharr user list` for audit (optional; cheap to add).
- Not exposed via HTTP on purpose — pre-seeding is an operator action, not
  an admin UI action.

### M10-7. Router-walk test

- Extend the public-route walker so a route counts as authenticated if the
  request carries either a valid session cookie **or** a valid proxy header
  from a trusted peer. The existing "public list is exact" assertion stays.

### M10-8. Frontend polish

- `routes/settings/+page.svelte`: when `capabilities.proxy_auth`, hide the
  "Change password" card with a "Signed in via proxy" note.
- `AppSidebar` or `AuthGate`: logout button's subtitle reads "Signed in via
  proxy" when the user's row is proxy-only. Needs a new capabilities field or
  a `/api/auth/me` extension (`proxy_only: bool`) — decide during
  implementation.
- No changes to the auth gate itself — proxy-auth means the gate never
  renders because the first `/api/auth/me` returns the user.

### M10-9. Install guide section

- New section "Running behind Authelia / Authentik / Cloudflare Access" in
  the README or a linked `docs/install/proxy-auth.md`.
- Three worked examples: Traefik + Authelia (`ForwardAuth`), Caddy +
  Authentik (forward_auth), nginx + OAuth2-Proxy (`auth_request`). Each
  names the header the proxy must set and the trusted-proxies value Flasharr
  needs.
- Cloudflare Access note: `CF-Access-Authenticated-User-Email` is an email,
  not a username — the operator must map it to a local name upstream, because
  Flasharr usernames are ASCII-only.

### M10-10. Staging acceptance

- `scripts/staging/m10-acceptance.mjs`:
  1. Deploy with `FLASHARR_AUTH_HEADER=Remote-User` and
     `FLASHARR_TRUSTED_PROXIES` set to a test proxy.
  2. Request `/api/auth/me` with the header from the proxy IP → 200 + user.
  3. Same request from an untrusted IP → 401 session_required.
  4. Same request with an unknown username → 401 + info-log line.
  5. `/api/setup/status` with empty user table + header configured →
     `setup_needed: false`.
  6. `POST /api/auth/login` with a proxy-provisioned username → 401.
- Run on staging after M8 cutover; results appended to `RESULTS.md`.
