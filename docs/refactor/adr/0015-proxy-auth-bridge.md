# 0015. Proxy-auth (Authelia) bridge for login

## Status

Accepted (design only — implementation parked; see `docs/refactor/tasks/M10-proxy-auth.md`).

## Context

The admin UI is gated by a password-based session (`specs/settings-auth.md`,
ADR 0013's setup flow). Every browser shows the `AuthGate` until it holds a
`flasharr_session` cookie issued by `POST /api/auth/login` or `/api/setup`.

Operators already running an identity-aware reverse proxy (Authelia + Traefik,
Authentik + Caddy, nginx + OAuth2-Proxy, Cloudflare Access) have authenticated
the user before the request reaches Flasharr. The proxy forwards the verified
identity in a header — conventionally `Remote-User`, sometimes `X-Remote-User`
or a custom one — and expects the upstream app to honour it. Today Flasharr
ignores those headers entirely, forcing a second password and a second session
cookie for every operator who has already signed in once.

The bridge must:

1. Let a proxy-authenticated browser skip `AuthGate` without a second login.
2. Keep the local password path working as a fallback when no proxy is in front.
3. Never trust the header from an untrusted peer (spoof guard).
4. Never let a proxy-provisioned identity escalate past a pre-seeded admin's
   trust boundary.

The non-goal is federated identity, group-based RBAC, or OIDC — all of which
grow the surface past what one homelab operator needs.

## Decision

### Trust model

The proxy-auth header is trusted only when **both** of these hold:

- `FLASHARR_AUTH_HEADER` is set to a non-empty header name
  (e.g. `Remote-User`).
- The request's client address — computed by `ClientOptions::client_key`
  through the existing `FLASHARR_TRUSTED_PROXIES` gate — is itself a trusted
  proxy.

Any other source with the header set is **warn-logged and ignored**, falling
through to the cookie check. This reuses the same trust decision the server
already makes for `X-Forwarded-For` (`backend/crates/server/src/http/client.rs`),
so a misconfigured proxy that lets the outside world set `Remote-User` cannot
impersonate a local user.

### Provisioning model: pre-seeded users only

Auto-provisioning was rejected. A misconfigured Authelia policy that lets an
unintended group reach Flasharr would silently create admins in the local
store. The rule here is:

- The username in the header is looked up with
  `UserRepo::find_by_username`.
- Miss → fall through to cookie/login (and info-log "proxy user not provisioned").
- Hit → issue a session for that user exactly as `login` does, but without a
  password check.

Provisioning is the operator's job, via a CLI command or a one-time setup form
that takes only a username (no password — the user authenticates at the proxy).
The existing `/api/setup` flow stays password-based so the bootstrap path does
not depend on the proxy being reachable.

### Session issuance

The middleware inserts a `SessionUser` into request extensions the same way
`require_session` does today, so downstream handlers see no difference. A
**real session cookie is still written** on the first proxied request (the
browser needs it for WebSocket reconnect and for any request that arrives
without the proxy header, e.g. a direct-IP health check). The cookie has the
same `Secure`/`HttpOnly`/`SameSite` flags the existing flow produces.

Logout ends the local session; the proxy session is the proxy's problem. A
browser refresh after logout re-authenticates at the proxy and is issued a
fresh Flasharr session — no UX change.

### Sentinel password hash

Proxy-provisioned users are stored with a password hash value `$proxy$` that
`password::verify` always rejects. This means:

- `/api/auth/login` with that username always fails — the only entry point is
  the proxy header.
- `/api/auth/password` with that user as the target always fails (the current
  hash is not a real bcrypt/argon2 output, so the verify step rejects).
- The row is otherwise a normal `User` — same id, same `SessionRecord` shape.

A future operator who wants to give the same identity a local password can do
so via a CLI "promote" command that overwrites the sentinel hash; that command
is not in scope here.

### Setup-status interaction

`GET /api/setup/status` today returns `setup_needed = true` iff the user
table is empty. With proxy-auth configured, the setup wizard must **not** run
even on an empty table — the operator provisions the first user at the proxy,
then the header provisions the local row on first request. The endpoint is
extended:

```
setup_needed = (user_count == 0) && !proxy_auth_configured
```

`/api/capabilities` gains a `proxy_auth: bool` flag so the frontend can hide
the password-change form and adapt the logout copy when the user is signed in
via proxy.

### Header normalisation

The header value is trimmed, lowercased, and truncated to the username column
length. An empty value is treated as absent. Non-ASCII values are rejected
(the username column is already ASCII-only per `password::check_username`),
so an operator whose proxy forwards emails or display names must map them to a
local username upstream.

## Consequences

### Positive

- Operators behind Authelia/Authentik/CF Access no longer double-login.
- Trust model reuses the existing `TRUSTED_PROXIES` decision — no new surface.
- Local password path is unaffected when the header is absent.
- Pre-seeded model keeps the operator in the loop for every identity that can
  touch Flasharr; a leaked proxy policy does not become a remote-admin bug.

### Negative

- An operator who wants "any Authelia user can use Flasharr" must pre-seed
every identity, which is more steps than auto-provision. Documented in the
install guide as the deliberate trade.
- The sentinel `$proxy$` hash is a new value class in `password.rs` that
`verify` and `hash` must recognise; a bug there is a lock-out risk.

### Neutral

- The WebSocket reconnect path already sends the session cookie, so no
change there.
- The emulation API key (Newznab/SABnzbd) is unrelated — proxy-auth does not
apply to machine clients.

## Configuration

| Env var | Default | Meaning |
|---|---|---|
| `FLASHARR_AUTH_HEADER` | *(empty — feature off)* | Header the proxy forwards the verified username in. Example: `Remote-User`. |
| `FLASHARR_TRUSTED_PROXIES` | *(empty)* | Already exists. Must include the proxy's address for the header to be believed. |

Both are read by `ServerConfig::from_env()` alongside the existing vars; an
`AUTH_HEADER` set without any `TRUSTED_PROXIES` is a startup error (the
header would always be ignored).

## Test plan (deferred to implementation)

1. Unit: `proxy_auth` middleware accepts a trusted-peer request with the
   header, inserts `SessionUser`, skips cookie check.
2. Unit: same middleware ignores the header from an untrusted peer and falls
   through to 401.
3. Unit: unknown username with pre-seed-off falls through to cookie/login.
4. Router-walk: no route answers without a session **or** a proxy-header
   authentication, except the explicit public list.
5. Integration: `setup_needed` returns `false` when `AUTH_HEADER` is set and
   the user table is empty.
6. Password: `verify` against `$proxy$` always returns `false`; `login` for
   that user always fails.

## Security review notes (for M8-2)

This ADR does **not** change the M8-2 checklist's answers:

- Route session requirement: unchanged; `proxy_auth` runs before
  `require_session` and inserts the same `SessionUser` extension.
- No secret is logged: the header value is a username, not a credential;
  warn-log lines redact it to length only.
- Cookie flags: unchanged.
- Throttle: proxy-auth does not engage the login throttle (different trust
  domain).
