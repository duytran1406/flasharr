# 0005. HTTP API conventions

## Context
The legacy API has 185 routes with four error shapes (AUDIT R14), `200` responses that carry `success: false`, and four route groups that are reachable without a login (R5). The user allowed any endpoint to change.

## Decision
1. **Paths.** Everything under `/api`, resource-oriented, plural nouns: `/api/acquisitions`, `/api/searches`, `/api/torrents`, `/api/settings/{section}`, `/api/plugin-instances`. Actions that are not plain updates are sub-resources with `POST`: `/api/acquisitions/{id}/pause`.
2. **Emulation routes** keep the paths Sonarr and Radarr expect; `specs/emulation.md` lists them.
3. **Authentication.** Every route requires a session. The exceptions are an explicit list in one place: health, login, and setup while no user exists. Emulation routes require the API key. A test walks the router and fails if a route is public and not on the list.
4. **Errors.** The HTTP status says what kind. The body is always `{"error": {"code": "...", "message": "...", "details": {...}}}`. `code` is a stable snake_case identifier the frontend can switch on; `message` is for people; `details` is optional. There is no `200` with `success: false`.
5. **Lists.** A list accepts `sort`, `filter`, `limit`, `cursor` and returns `{"items": [...], "total": n, "next_cursor": "..."}`. Sorting and filtering happen on the server.
6. **Handlers are thin.** Parse, call one application service, map the result. A handler does not build an HTTP client or run SQL.
7. **Secrets never leave.** A response shows whether a secret is set, never its value. Download URLs that contain provider keys stay on the server; the browser sends back a candidate id.

### Error codes and statuses (added in M1-6)

`CoreError` classes map to statuses and codes in `server/src/http/error.rs`:

| Source | Status | `code` | Notes |
|---|---|---|---|
| `Invalid` | 422 | `invalid` | Field errors go in `details.fields` as `[{"field", "message"}]` |
| `NotFound` | 404 | `not_found` | Also every unknown path under `/api`, never the frontend's `index.html` |
| `Auth` | 401 | `auth_failed` | Credentials sent with the request, or held for a provider, were refused |
| `RateLimited` | 429 | `rate_limited` | `Retry-After` header in whole seconds, rounded up |
| `Transient` | 503 | `temporarily_unavailable` | |
| `Unavailable` | 503 | `unavailable` | |
| `Permanent` | 500 | `failed` | Logged at warn level with its message (messages carry no secrets) |
| No session, or an expired one | 401 | `session_required` | |
| A WebSocket upgrade from an `Origin` that is neither the request's host nor a configured CORS origin | 403 | `forbidden` | Added with the WebSocket feed (M1-7) |
| Malformed JSON body, missing JSON content type, bad query string or path parameter | 400 | `bad_request` | Handlers use `ApiJson`, `ApiQuery`, `ApiPath` from `http/extract.rs` instead of axum's extractors, whose rejections are plain text |
| Wrong method on an existing path | 405 | `method_not_allowed` | The `Allow` header is kept |

There are two 401 codes on purpose. The frontend sends the user to the login page only on `session_required`. On `auth_failed` it shows the message where the action was taken, for example "Prowlarr refused the API key" on the settings form, and keeps the user where they are.

The session cookie is `flasharr_session`. Routes are public only when listed by exact method and path in `PUBLIC_ROUTES` (`server/src/http/auth_layer.rs`); there are no prefix or suffix rules.

## Reasons
- One error shape lets `lib/api/client.ts` turn every failure into one `ApiError` class.
- A router-walk test makes an unauthenticated route a failing build instead of a finding in an audit.
- Server-side sort and filter are needed for the torrent manager, where the list can hold thousands of rows.

## Consequences
- Error codes are an enum in the server crate, exported to TypeScript (record 0004).
- The API has no version prefix while the only client is the bundled frontend. A prefix is decided again before a public release (M8-7).

## Checked against
- Nothing external. This record restates ARCHITECTURE section 9 and adds the error `code` rule.
