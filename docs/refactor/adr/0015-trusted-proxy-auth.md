# 0015. M10 Trusted Reverse-Proxy / Authelia SSO & Header API Key Authentication

## Status

Accepted and implemented (`KR3.4` / `m3-proxy-auth-m10`).

## Context

Flasharr operates as a single-owner media acquisition and embedded `*arr` server
deployed either directly on a home LAN or behind an identity-aware reverse proxy
such as Authelia + Traefik, Authentik + Caddy, nginx + OAuth2-Proxy, or
Cloudflare Access.

Three operational requirements must coexist without weakening Flasharr's
authentication boundary:

1. **Reverse-Proxy SSO (`trusted_proxy` and `hybrid`):** Operators who already
   authenticate at an edge proxy should reach Flasharr seamlessly via a verified
   upstream identity header (`Remote-User` by default, or a custom header such
   as `X-Forwarded-User`) without a redundant password prompt.
2. **Strict Zero-Spoof Guarantee:** Any client able to bypass the reverse proxy
   (or reach a container with an empty `FLASHARR_TRUSTED_PROXIES` list) could
   forge `Remote-User: admin` and `X-Forwarded-For: 127.0.0.1`. Proxy identity
   headers must NEVER be trusted unless the direct TCP peer IP matches an
   explicitly configured IPv4 or IPv6 CIDR block.
3. **Header API Key & Local Session Coexistence:** Automation scripts, CLI
   tools, and LAN browsers need constant-time header API key authentication
   (`X-Api-Key` or `Authorization: Bearer <token>`) alongside `flasharr_session`
   cookies while continuing to forbid query-parameter API keys (`?apikey=...`)
   on `/api/*` routes (`B-SEC-09`).

## Decision

### 1. Three Explicit Authentication Modes (`FLASHARR_AUTH_MODE`)

Authentication behavior in `require_session` (`server/src/http/auth_layer.rs`)
is governed by `ProxyAuthConfig` (`server/src/http/proxy_auth.rs`):

| Mode | `flasharr_session` Cookie | `X-Api-Key` / `Authorization: Bearer` | CIDR-Verified Proxy Header |
|---|---|---|---|
| `builtin` *(default)* | Accepted | Accepted | **Ignored completely** |
| `trusted_proxy` | Rejected (`401`) | Rejected (`401`) | **Accepted** (fail-closed if CIDRs empty) |
| `hybrid` | Accepted | Accepted | **Accepted** (fail-closed if CIDRs empty) |

Unknown `FLASHARR_AUTH_MODE` values (for example `none` or `disabled`) are
rejected at startup with `ConfigError::InvalidAuthMode`; there is no unauthenticated
mode.

### 2. Strict Zero-Spoof Security Rule

`ProxyAuthConfig::authenticate_proxy_header` trusts the configured user header
only when **all three** invariants hold simultaneously:

1. **Mode Gate:** `auth_mode` is `trusted_proxy` or `hybrid`.
2. **Direct TCP Peer CIDR Gate:** `trusted_proxies` is non-empty **and** the
   direct socket peer IP (`ConnectInfo<SocketAddr>` or test `PeerIp` extension —
   never `X-Forwarded-For` or `X-Real-IP`) falls within at least one configured
   IPv4/IPv6 `IpCidr` (supporting IPv4-mapped IPv6 dual-stack peers via
   `Ipv6Addr::to_ipv4_mapped`, while keeping `::1` distinct from IPv4). When
   `trusted_proxies` is empty or peer IP is absent, proxy headers always fail
   closed.
3. **Single Printable Username Gate:** Exactly one instance of the configured
   header is present (duplicate headers are rejected to prevent header
   smuggling), and its trimmed UTF-8 value is `1..=128` printable ASCII graphic
   characters (`0x21..=0x7E`), resolving to the single-administrator owner
   `SessionUser { user_id: 1 }` plus a `ProxyAuthenticatedUser { username }`
   request extension.

When an untrusted peer sends `Remote-User`, the attempt is warn-logged (without
logging secret/credential material) and ignored:

- In `trusted_proxy` mode (or `hybrid` mode without another valid credential),
  the request fails with `401 session_required`.
- In `hybrid` mode, if the request also carries a valid `flasharr_session`
  cookie or valid header API key, the spoofed proxy header is discarded and the
  verified cookie or API key authenticates the caller.

### 3. Header API Key Support on Protected API Routes

In `builtin` and `hybrid` modes, `require_session` accepts either:

- `X-Api-Key: <key>`
- `Authorization: Bearer <key>` (ASCII case-insensitive `Bearer` scheme)

Validation delegates to `AuthService::check_api_key`, which compares against the
encrypted secret store in constant time (`constant_time_eq`). Query-string keys
(`?apikey=...`) remain rejected on `/api/*` routes (`B-SEC-09`).

### 4. Runtime Inspection Endpoint (`GET /api/auth/config`)

`GET /api/auth/config` is mounted behind `require_session` (keeping
`PUBLIC_ROUTES` unchanged so internal proxy CIDRs and custom header names are
not exposed to unauthenticated scanners) and returns `AuthConfigResponse`:

- `auth_mode`: `"builtin" | "trusted_proxy" | "hybrid"`
- `proxy_user_header`: configured header name (default `"Remote-User"`)
- `trusted_proxies`: canonical CIDR strings (for example `["172.16.0.0/12", "::1/128"]`)
- `trusted_proxy_enabled`: `true` iff `auth_mode` accepts proxy headers and `trusted_proxies` is non-empty
- `local_auth_enabled`: `true` in `builtin` and `hybrid`
- `api_key_auth_enabled`: `true` in `builtin` and `hybrid`
- `authenticated_via_proxy`: `true` when the active request authenticated via the proxy header

## Configuration

| Environment Variable | Default | Description |
|---|---|---|
| `FLASHARR_AUTH_MODE` | `builtin` | `builtin`, `trusted_proxy`, or `hybrid`. |
| `FLASHARR_PROXY_USER_HEADER` | `Remote-User` | Valid HTTP header carrying the verified upstream username (e.g. `X-Forwarded-User`). |
| `FLASHARR_TRUSTED_PROXIES` | *(empty — fail-closed)* | Comma-separated IPv4/IPv6 addresses or CIDRs (e.g. `172.18.0.0/16, ::1/128`). |

## Consequences

- **Zero double-login behind Authelia/Authentik:** `GET /api/auth/me` succeeds
  immediately with the proxy-forwarded username when arriving from a trusted
  proxy CIDR.
- **Fail-closed misconfiguration safety:** Setting `FLASHARR_AUTH_MODE=trusted_proxy`
  while forgetting `FLASHARR_TRUSTED_PROXIES` rejects all proxy headers with
  `401 session_required` and emits a clear warning log.
- **Public surface unchanged:** `PUBLIC_ROUTES` retains its exact 5-route
  allowlist, and the router-walk invariant continues to hold across every API
  endpoint.
