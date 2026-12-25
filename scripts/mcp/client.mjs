/**
 * Zero-dependency Flasharr HTTP & Multiplexed `/api/ws` RFC 6455 Client.
 *
 * Compatible with both Node 20 and Node 22+ using only built-in `node:*` modules.
 * Supports header API keys (`X-Api-Key`), Bearer tokens, session cookies, M10
 * trusted-proxy headers (`Remote-User`), optional custom TLS CA (`FLASHARR_MCP_TLS_CA_FILE`),
 * and optional lazy credential login. Never passes API keys in URL query strings (`ADR-0015`).
 */

import crypto from 'node:crypto';
import fs from 'node:fs';
import http from 'node:http';
import https from 'node:https';

const WS_GUID = '258EAFA5-E914-47DA-95CA-C5AB0DC85B11';
const MAX_WS_PAYLOAD_BYTES = 8 * 1024 * 1024;
const MAX_HTTP_BODY_BYTES = 16 * 1024 * 1024;
const DEFAULT_HTTP_TIMEOUT_MS = 15_000;
const MAX_SAME_ORIGIN_GET_REDIRECTS = 3;

/**
 * Unmaps IPv4-mapped IPv6 host literals (e.g. `::ffff:192.168.1.112` or `::ffff:c0a8:170`)
 * to canonical dotted IPv4 (`192.168.1.112`) so protected-host checks cannot be bypassed.
 */
export function canonicalizeHostname(rawHostname) {
  let host = String(rawHostname ?? '')
    .trim()
    .toLowerCase();
  if (host.startsWith('[') && host.endsWith(']')) {
    host = host.slice(1, -1);
  }
  host = host.replace(/\.+$/, '');

  const dottedV4 = host.match(
    /^(?:::ffff:|0{1,4}(?::0{1,4}){4}:ffff:)(\d{1,3}(?:\.\d{1,3}){3})$/i,
  );
  if (dottedV4) {
    return dottedV4[1];
  }

  const hexV4 = host.match(
    /^(?:::ffff:|0{1,4}(?::0{1,4}){4}:ffff:)([0-9a-f]{1,4}):([0-9a-f]{1,4})$/i,
  );
  if (hexV4) {
    const hi = parseInt(hexV4[1], 16);
    const lo = parseInt(hexV4[2], 16);
    return `${(hi >> 8) & 0xff}.${hi & 0xff}.${(lo >> 8) & 0xff}.${lo & 0xff}`;
  }

  return host;
}

/**
 * Extracts canonical `{ hostname, port }` from a parsed `URL`.
 */
export function canonicalizeUrlEndpoint(parsedUrl) {
  const u = parsedUrl instanceof URL ? parsedUrl : new URL(String(parsedUrl));
  const hostname = canonicalizeHostname(u.hostname);
  const port = u.port ? Number(u.port) : u.protocol === 'https:' ? 443 : 80;
  return { hostname, port, key: `${hostname}:${port}` };
}

/**
 * Parses a `FLASHARR_MCP_PROTECTED_HOSTS` token into either `{ hostname, port }`
 * (exact port protected) or `{ hostname, port: null }` (all ports on host protected).
 */
export function parseProtectedHostRule(rawToken) {
  const trimmed = String(rawToken ?? '').trim();
  if (!trimmed) return null;

  const hasScheme = /^[a-z][a-z0-9+.-]*:\/\//i.test(trimmed);
  const candidate = hasScheme ? trimmed : `http://${trimmed}`;
  let parsed;
  try {
    parsed = new URL(candidate);
  } catch {
    return null;
  }

  const hostname = canonicalizeHostname(parsed.hostname);
  if (!hostname) return null;

  // Detect whether an explicit `:port` was written in the original token.
  const authorityPart = hasScheme
    ? trimmed.replace(/^[a-z][a-z0-9+.-]*:\/\//i, '').split('/')[0]
    : trimmed.split('/')[0];
  let explicitPort = null;
  const bracketPortMatch = authorityPart.match(/^\[[^\]]+\]:(\d+)$/);
  const plainPortMatch = !authorityPart.startsWith('[')
    ? authorityPart.match(/:(\d+)$/)
    : null;
  if (bracketPortMatch) {
    explicitPort = Number(bracketPortMatch[1]);
  } else if (plainPortMatch) {
    explicitPort = Number(plainPortMatch[1]);
  } else if (hasScheme) {
    explicitPort = parsed.protocol === 'https:' ? 443 : 80;
  }

  return { hostname, port: explicitPort };
}

/**
 * Returns true if `targetUrl` matches any rule in `protectedRules`.
 */
export function isProtectedEndpoint(targetUrl, protectedRules = []) {
  const { hostname, port } = canonicalizeUrlEndpoint(targetUrl);
  for (const rule of protectedRules) {
    if (!rule) continue;
    if (rule.hostname === hostname && (rule.port === null || rule.port === port)) {
      return true;
    }
  }
  return false;
}

/**
 * Normalizes and validates an HTTP(S) Flasharr base URL (strips trailing slashes).
 */
export function normalizeBaseUrl(rawUrl, fallback = 'http://127.0.0.1:8484') {
  const candidate = String(rawUrl ?? '').trim() || fallback;
  let parsed;
  try {
    parsed = new URL(candidate);
  } catch {
    throw new Error(`Invalid Flasharr base_url "${candidate}": expected http:// or https:// URL.`);
  }
  if (parsed.protocol !== 'http:' && parsed.protocol !== 'https:') {
    throw new Error(
      `Unsupported protocol "${parsed.protocol}" in base_url: only http: and https: are allowed.`,
    );
  }
  if (parsed.username || parsed.password) {
    throw new Error('Credentials embedded in base_url are not permitted; use FLASHARR_MCP_API_KEY.');
  }
  if (parsed.search || parsed.hash) {
    throw new Error('Query parameters and fragments are not permitted in base_url.');
  }
  const pathname = parsed.pathname.replace(/\/+$/, '');
  return `${parsed.origin}${pathname}`;
}

/**
 * Scrubs known secret values and common credential patterns from text before returning to an LLM.
 */
export function scrubSecrets(text, knownSecrets = []) {
  let out = String(text ?? '');
  for (const secret of knownSecrets) {
    if (typeof secret === 'string' && secret.trim().length >= 4) {
      out = out.split(secret.trim()).join('[REDACTED]');
    }
  }
  out = out.replace(/\b(Bearer\s+)[A-Za-z0-9._~+/=-]+/gi, '$1[REDACTED]');
  out = out.replace(/\b(flasharr_session=)[^;\s"',})\]&]+/gi, '$1[REDACTED]');
  out = out.replace(
    /([?&](?:apikey|api_key|api-key|app_key|passkey|token|access_token|refresh_token|password|passwd|secret|session_id)=)[^&\s"',})\]#]+/gi,
    '$1[REDACTED]',
  );
  out = out.replace(
    /\b((?:x-api-key|api_key|api-key|apikey|app_key|passkey|access_token|refresh_token|password|passwd|session_id)\s*[:=]\s*["']?)(?!true\b|false\b|null\b|\[REDACTED\]|\[|\{)[^\s"',;})\]&]+/gi,
    '$1[REDACTED]',
  );
  out = out.replace(/(https?:\/\/)([^/\s:@]+:[^/\s@]+@)/gi, '$1[REDACTED]@');
  out = out.replace(
    /(https?:\/\/(?:ptb\.|canary\.)?discord(?:app)?\.com\/api\/webhooks\/\d+\/)[A-Za-z0-9_-]+/gi,
    '$1[REDACTED]',
  );
  out = out.replace(
    /(https?:\/\/hooks\.slack\.com\/services\/[A-Z0-9]+\/[A-Z0-9]+\/)[A-Za-z0-9]+/gi,
    '$1[REDACTED]',
  );
  return out;
}

/**
 * Resolves runtime client configuration from an environment object.
 */
export function resolveClientEnv(env = process.env) {
  const defaultBaseUrl = normalizeBaseUrl(
    env.FLASHARR_MCP_URL || env.FLASHARR_URL || 'http://127.0.0.1:8484',
  );
  const apiKey = (env.FLASHARR_MCP_API_KEY || env.FLASHARR_API_KEY || '').trim();
  const bearerToken = (env.FLASHARR_MCP_BEARER_TOKEN || '').trim();
  const sessionCookie = (env.FLASHARR_MCP_SESSION_COOKIE || '').trim();
  const remoteUser = (env.FLASHARR_MCP_REMOTE_USER || '').trim();
  const proxyUserHeader = (env.FLASHARR_PROXY_USER_HEADER || 'Remote-User').trim() || 'Remote-User';
  const username = (env.FLASHARR_MCP_USERNAME || '').trim();
  const password = env.FLASHARR_MCP_PASSWORD || '';
  const allowActions = String(env.FLASHARR_MCP_ALLOW_ACTIONS || '').trim().toLowerCase() === 'true';
  const tlsCaFile = (env.FLASHARR_MCP_TLS_CA_FILE || '').trim();

  const protectedHostsRaw =
    env.FLASHARR_MCP_PROTECTED_HOSTS !== undefined
      ? String(env.FLASHARR_MCP_PROTECTED_HOSTS)
      : '192.168.1.112:8484';

  const protectedHostTokens = protectedHostsRaw
    .split(',')
    .map((s) => s.trim())
    .filter(Boolean);
  const protectedHostRules = protectedHostTokens
    .map(parseProtectedHostRule)
    .filter(Boolean);
  const protectedHosts = new Set(
    protectedHostRules.map((r) => (r.port !== null ? `${r.hostname}:${r.port}` : r.hostname)),
  );

  const rawCookieVal = sessionCookie.includes('=')
    ? sessionCookie.split('=').slice(1).join('=').split(';')[0].trim()
    : sessionCookie;

  const knownSecretsSet = new Set(
    [apiKey, bearerToken, sessionCookie, rawCookieVal, password].filter(
      (s) => typeof s === 'string' && s.trim().length >= 4,
    ),
  );

  let customCa = null;
  if (tlsCaFile) {
    customCa = fs.readFileSync(tlsCaFile);
  }

  return {
    defaultBaseUrl,
    apiKey,
    bearerToken,
    sessionCookie,
    remoteUser,
    proxyUserHeader,
    username,
    password,
    allowActions,
    tlsCaFile,
    customCa,
    protectedHosts,
    protectedHostRules,
    knownSecrets: knownSecretsSet,
  };
}

/**
 * Extracts `flasharr_session=<token>` from an array or string of `Set-Cookie` headers.
 */
function extractFlasharrSessionCookie(setCookieHeaders) {
  const list = Array.isArray(setCookieHeaders)
    ? setCookieHeaders
    : typeof setCookieHeaders === 'string' && setCookieHeaders
      ? [setCookieHeaders]
      : [];

  for (const headerVal of list) {
    const firstPair = String(headerVal).split(';')[0].trim();
    const eqIdx = firstPair.indexOf('=');
    if (eqIdx <= 0) continue;
    const name = firstPair.slice(0, eqIdx).trim();
    const token = firstPair.slice(eqIdx + 1).trim();
    if (name === 'flasharr_session' && token) {
      return { pair: `flasharr_session=${token}`, token };
    }
  }
  return null;
}

/**
 * Builds an authenticated Flasharr HTTP + `/api/ws` client.
 */
export function createFlasharrClient(env = process.env, { tlsOptions = {} } = {}) {
  const cfg = resolveClientEnv(env);
  const loginCookiesByOrigin = new Map();

  function getTlsRequestOptions() {
    const opts = {};
    if (cfg.customCa) {
      opts.ca = cfg.customCa;
    }
    if (tlsOptions && typeof tlsOptions === 'object') {
      if (tlsOptions.ca !== undefined) opts.ca = tlsOptions.ca;
      if (tlsOptions.rejectUnauthorized !== undefined) {
        opts.rejectUnauthorized = tlsOptions.rejectUnauthorized;
      }
    }
    return opts;
  }

  function rememberSecret(secretVal) {
    if (typeof secretVal !== 'string' || secretVal.trim().length < 4) return;
    if (cfg.knownSecrets.size > 128) {
      // Bound dynamic secret set size while preserving initial env secrets.
      const first = cfg.knownSecrets.values().next().value;
      if (first) cfg.knownSecrets.delete(first);
    }
    cfg.knownSecrets.add(secretVal.trim());
  }

  function assertHostNotProtected(baseUrl) {
    const normalized = normalizeBaseUrl(baseUrl, cfg.defaultBaseUrl);
    if (isProtectedEndpoint(normalized, cfg.protectedHostRules)) {
      const { key } = canonicalizeUrlEndpoint(normalized);
      const err = new Error(
        `Target host "${key}" matches FLASHARR_MCP_PROTECTED_HOSTS and cannot receive non-GET or mutating requests via MCP.`,
      );
      err.code = 'PROTECTED_HOST';
      throw err;
    }
    return normalized;
  }

  function assertActionAllowed(baseUrl) {
    if (!cfg.allowActions) {
      const err = new Error(
        'Mutating/operational actions are disabled by default (read-only safety mode). ' +
          'Set FLASHARR_MCP_ALLOW_ACTIONS=true in the MCP server environment to enable flasharr_safe_action.',
      );
      err.code = 'ACTIONS_DISABLED';
      throw err;
    }
    assertHostNotProtected(baseUrl);
  }

  function buildAuthHeaders(baseUrl) {
    const headers = {};
    if (cfg.apiKey) {
      headers['X-Api-Key'] = cfg.apiKey;
    }
    if (cfg.bearerToken) {
      headers.Authorization = `Bearer ${cfg.bearerToken}`;
    }
    const cachedCookie = loginCookiesByOrigin.get(baseUrl);
    const rawCookie = cfg.sessionCookie || cachedCookie || '';
    if (rawCookie) {
      headers.Cookie = rawCookie.includes('=') ? rawCookie : `flasharr_session=${rawCookie}`;
    }
    if (cfg.remoteUser) {
      headers[cfg.proxyUserHeader] = cfg.remoteUser;
    }
    return headers;
  }

  function hasConfiguredAuth(baseUrl) {
    return Boolean(
      cfg.apiKey ||
        cfg.bearerToken ||
        cfg.sessionCookie ||
        cfg.remoteUser ||
        loginCookiesByOrigin.has(baseUrl) ||
        (cfg.username && cfg.password),
    );
  }

  async function ensureLazyLogin(baseUrl, timeoutMs = DEFAULT_HTTP_TIMEOUT_MS) {
    if (
      cfg.apiKey ||
      cfg.bearerToken ||
      cfg.sessionCookie ||
      cfg.remoteUser ||
      loginCookiesByOrigin.has(baseUrl) ||
      !cfg.username ||
      !cfg.password
    ) {
      return false;
    }
    // Never send POST /api/auth/login to a protected host.
    if (isProtectedEndpoint(baseUrl, cfg.protectedHostRules)) {
      return false;
    }
    const res = await rawHttpRequest(baseUrl, 'POST', '/api/auth/login', {
      body: { username: cfg.username, password: cfg.password },
      timeoutMs,
      includeAuth: false,
    });
    if (res.status === 200 && res.setCookies.length > 0) {
      const extracted = extractFlasharrSessionCookie(res.setCookies);
      if (extracted) {
        loginCookiesByOrigin.set(baseUrl, extracted.pair);
        rememberSecret(extracted.pair);
        rememberSecret(extracted.token);
        return true;
      }
    }
    return false;
  }

  function executeSingleHttpCall(fullUrl, upperMethod, reqHeaders, bodyBuf, timeoutMs) {
    const parsed = new URL(fullUrl);
    const isTls = parsed.protocol === 'https:';
    const transport = isTls ? https : http;

    return new Promise((resolve, reject) => {
      let settled = false;
      const req = transport.request(
        {
          protocol: parsed.protocol,
          hostname: parsed.hostname.replace(/^\[|\]$/g, ''),
          port: parsed.port || (isTls ? 443 : 80),
          path: `${parsed.pathname}${parsed.search}`,
          method: upperMethod,
          headers: reqHeaders,
          ...(isTls ? getTlsRequestOptions() : {}),
        },
        (res) => {
          const chunks = [];
          let totalBytes = 0;

          res.on('data', (chunk) => {
            totalBytes += chunk.length;
            if (totalBytes > MAX_HTTP_BODY_BYTES) {
              if (!settled) {
                settled = true;
                clearTimeout(timer);
                req.destroy();
                reject(new Error(`Response exceeded ${MAX_HTTP_BODY_BYTES} byte safety limit.`));
              }
              return;
            }
            chunks.push(chunk);
          });

          res.on('error', (err) => {
            if (settled) return;
            settled = true;
            clearTimeout(timer);
            reject(err);
          });

          res.on('end', () => {
            if (settled) return;
            settled = true;
            clearTimeout(timer);
            const rawText = Buffer.concat(chunks).toString('utf8');
            const status = res.statusCode || 0;
            const contentType = String(res.headers['content-type'] || '');
            const rawSetCookie = res.headers['set-cookie'];
            const setCookies = Array.isArray(rawSetCookie)
              ? rawSetCookie
              : rawSetCookie
                ? [String(rawSetCookie)]
                : [];
            const location = res.headers.location ? String(res.headers.location) : '';

            resolve({
              status,
              contentType,
              setCookies,
              location,
              rawText,
            });
          });
        },
      );

      const timer = setTimeout(() => {
        if (settled) return;
        settled = true;
        req.destroy();
        reject(new Error(`Timed out after ${timeoutMs}ms`));
      }, timeoutMs);
      timer.unref?.();

      req.on('error', (err) => {
        if (settled) return;
        settled = true;
        clearTimeout(timer);
        reject(err);
      });

      if (bodyBuf && bodyBuf.length > 0) {
        req.write(bodyBuf);
      }
      req.end();
    });
  }

  async function rawHttpRequest(
    baseUrl,
    method,
    routePath,
    { query, body, headers = {}, timeoutMs = DEFAULT_HTTP_TIMEOUT_MS, includeAuth = true } = {},
  ) {
    const upperMethod = String(method || 'GET').trim().toUpperCase();
    const targetBase = normalizeBaseUrl(baseUrl, cfg.defaultBaseUrl);

    // Transport-level safety invariant: non-GET/HEAD requests NEVER touch protected hosts.
    if (upperMethod !== 'GET' && upperMethod !== 'HEAD') {
      assertHostNotProtected(targetBase);
    }

    const params = new URLSearchParams();
    if (query && typeof query === 'object') {
      for (const [k, v] of Object.entries(query)) {
        if (v !== undefined && v !== null && v !== '') {
          params.append(k, String(v));
        }
      }
    }
    const qs = params.toString();
    const sep = routePath.includes('?') ? '&' : '?';
    let currentUrl = `${targetBase}${routePath}${qs ? `${sep}${qs}` : ''}`;
    const initialOriginKey = canonicalizeUrlEndpoint(currentUrl).key;
    const initialProtocol = new URL(currentUrl).protocol;

    const reqHeaders = {
      Accept: 'application/json, text/html;q=0.8, */*;q=0.5',
      Connection: 'close',
      ...(includeAuth ? buildAuthHeaders(targetBase) : {}),
      ...headers,
    };

    let bodyBuf = null;
    if (body !== undefined && upperMethod !== 'GET' && upperMethod !== 'HEAD') {
      const serialized = typeof body === 'string' ? body : JSON.stringify(body);
      bodyBuf = Buffer.from(serialized, 'utf8');
      if (!reqHeaders['Content-Type'] && !reqHeaders['content-type']) {
        reqHeaders['Content-Type'] = 'application/json';
      }
      reqHeaders['Content-Length'] = String(bodyBuf.length);
    }

    let rawRes;
    const startedAt = Date.now();
    for (let hop = 0; hop <= MAX_SAME_ORIGIN_GET_REDIRECTS; hop += 1) {
      try {
        rawRes = await executeSingleHttpCall(
          currentUrl,
          upperMethod,
          reqHeaders,
          bodyBuf,
          timeoutMs,
        );
      } catch (err) {
        const reason = scrubSecrets(
          err?.cause?.message || err?.message || String(err),
          cfg.knownSecrets,
        );
        const wrapped = new Error(
          `Flasharr request ${upperMethod} ${targetBase}${routePath} failed: ${reason}`,
        );
        wrapped.code = 'NETWORK_ERROR';
        throw wrapped;
      }

      const isRedirect =
        (rawRes.status === 301 ||
          rawRes.status === 302 ||
          rawRes.status === 303 ||
          rawRes.status === 307 ||
          rawRes.status === 308) &&
        Boolean(rawRes.location);

      if (!isRedirect) {
        break;
      }

      // Never follow redirects on non-GET/HEAD requests, and never follow cross-origin redirects
      // (prevents leaking X-Api-Key / Remote-User across origins or onto protected hosts).
      let nextParsed;
      try {
        nextParsed = new URL(rawRes.location, currentUrl);
      } catch {
        break;
      }
      const nextEndpoint = canonicalizeUrlEndpoint(nextParsed);
      const sameOrigin =
        nextParsed.protocol === initialProtocol && nextEndpoint.key === initialOriginKey;

      if ((upperMethod !== 'GET' && upperMethod !== 'HEAD') || !sameOrigin) {
        const err = new Error(
          `Blocked unsafe HTTP ${rawRes.status} redirect on ${upperMethod} ${targetBase}${routePath} -> ${nextParsed.origin}${nextParsed.pathname}.`,
        );
        err.code = 'UNSAFE_REDIRECT';
        throw err;
      }

      if (hop === MAX_SAME_ORIGIN_GET_REDIRECTS) {
        break;
      }
      currentUrl = nextParsed.toString();
    }

    let json = null;
    const trimmed = rawRes.rawText.trim();
    if (
      rawRes.contentType.includes('application/json') ||
      trimmed.startsWith('{') ||
      trimmed.startsWith('[')
    ) {
      try {
        json = JSON.parse(trimmed);
      } catch {
        json = null;
      }
    }

    return {
      ok: rawRes.status >= 200 && rawRes.status < 300,
      status: rawRes.status,
      contentType: rawRes.contentType,
      setCookie: rawRes.setCookies[0] || '',
      setCookies: rawRes.setCookies,
      rawText: scrubSecrets(rawRes.rawText, cfg.knownSecrets),
      json,
      durationMs: Date.now() - startedAt,
      url: `${targetBase}${routePath}`,
    };
  }

  async function request(method, routePath, opts = {}) {
    const targetBase = normalizeBaseUrl(opts.baseUrl, cfg.defaultBaseUrl);
    const upperMethod = String(method || 'GET').trim().toUpperCase();
    if (upperMethod !== 'GET' && upperMethod !== 'HEAD') {
      assertHostNotProtected(targetBase);
    }
    if (opts.includeAuth !== false) {
      await ensureLazyLogin(targetBase, opts.timeoutMs);
    }
    let res = await rawHttpRequest(targetBase, upperMethod, routePath, opts);
    if (
      res.status === 401 &&
      opts.includeAuth !== false &&
      loginCookiesByOrigin.has(targetBase) &&
      cfg.username &&
      cfg.password
    ) {
      loginCookiesByOrigin.delete(targetBase);
      const relogged = await ensureLazyLogin(targetBase, opts.timeoutMs);
      if (relogged) {
        res = await rawHttpRequest(targetBase, upperMethod, routePath, opts);
      }
    }
    return res;
  }

  /**
   * Connects to `GET /api/ws`, subscribes to `topics`, automatically answers
   * both RFC 6455 control pings and Flasharr `{"type":"ping"}` frames, and collects
   * server messages until `durationMs`, `maxEvents`, or `stopWhen(state)` triggers.
   */
  async function collectWsEvents({
    baseUrl,
    topics = ['acquisition'],
    after = 0,
    durationMs = 1500,
    maxEvents = 50,
    connectTimeoutMs = 5000,
    stopWhen = null,
    onSubscribed = null,
    onBeforeClose = null,
  } = {}) {
    const targetBase = normalizeBaseUrl(baseUrl, cfg.defaultBaseUrl);
    const uniqueTopics = [...new Set(topics.map((t) => String(t).trim()).filter(Boolean))];
    await ensureLazyLogin(targetBase, connectTimeoutMs);

    const parsed = new URL(`${targetBase}/api/ws`);
    const isTls = parsed.protocol === 'https:';
    const transport = isTls ? https : http;

    const wsKey = crypto.randomBytes(16).toString('base64');
    const expectedAccept = crypto
      .createHash('sha1')
      .update(wsKey + WS_GUID)
      .digest('base64');

    const headers = {
      ...buildAuthHeaders(targetBase),
      Connection: 'Upgrade',
      Upgrade: 'websocket',
      'Sec-WebSocket-Version': '13',
      'Sec-WebSocket-Key': wsKey,
    };

    return new Promise((resolve, reject) => {
      let settled = false;
      let reqRef = null;
      let socketRef = null;
      let durationTimer = null;
      let connectTimer = null;
      let closeSent = false;

      const state = {
        baseUrl: targetBase,
        subscribed: [],
        events: [],
        resyncs: [],
        errors: [],
        pingsAnswered: 0,
        totalEventItems: 0,
        stoppedReason: 'duration_elapsed',
      };

      const cleanupTimers = () => {
        if (connectTimer) {
          clearTimeout(connectTimer);
          connectTimer = null;
        }
        if (durationTimer) {
          clearTimeout(durationTimer);
          durationTimer = null;
        }
      };

      const closeSocketCleanly = () => {
        if (socketRef && !socketRef.destroyed) {
          const sock = socketRef;
          try {
            if (!closeSent) {
              closeSent = true;
              const closePayload = Buffer.alloc(2);
              closePayload.writeUInt16BE(1000, 0);
              sock.write(encodeClientWsFrame(0x8, closePayload));
            }
            sock.end();
            sock.unref?.();
            const hardClose = setTimeout(() => {
              if (!sock.destroyed) sock.destroy();
            }, 250);
            hardClose.unref?.();
          } catch {
            sock.destroy();
          }
        }
      };

      const finishOk = (reason) => {
        if (settled) return;
        settled = true;
        state.stoppedReason = reason;
        cleanupTimers();
        if (typeof onBeforeClose === 'function') {
          Promise.resolve(onBeforeClose(state))
            .catch((cbErr) => {
              state.beforeCloseError = scrubSecrets(
                cbErr?.message || String(cbErr),
                cfg.knownSecrets,
              );
            })
            .finally(() => {
              closeSocketCleanly();
              resolve(state);
            });
          return;
        }
        closeSocketCleanly();
        resolve(state);
      };

      const finishErr = (err) => {
        if (settled) return;
        settled = true;
        cleanupTimers();
        if (socketRef && !socketRef.destroyed) {
          socketRef.destroy();
        }
        if (reqRef && !reqRef.destroyed) {
          reqRef.destroy();
        }
        const msg = scrubSecrets(err?.message || String(err), cfg.knownSecrets);
        const wrapped = new Error(msg);
        if (err?.status) wrapped.status = err.status;
        if (err?.errorCode) wrapped.errorCode = err.errorCode;
        reject(wrapped);
      };

      connectTimer = setTimeout(() => {
        finishErr(new Error(`Timed out connecting to ${targetBase}/api/ws after ${connectTimeoutMs}ms`));
      }, connectTimeoutMs);
      connectTimer.unref?.();

      const req = transport.request({
        protocol: parsed.protocol,
        hostname: parsed.hostname.replace(/^\[|\]$/g, ''),
        port: parsed.port || (isTls ? 443 : 80),
        path: `${parsed.pathname}${parsed.search}`,
        method: 'GET',
        headers,
        ...(isTls ? getTlsRequestOptions() : {}),
      });
      reqRef = req;

      req.on('error', (err) => {
        finishErr(new Error(`WebSocket connection to ${targetBase}/api/ws failed: ${err.message}`));
      });

      req.on('response', (res) => {
        const chunks = [];
        res.on('data', (c) => chunks.push(c));
        res.on('end', () => {
          const raw = Buffer.concat(chunks).toString('utf8');
          let parsedErr = null;
          try {
            parsedErr = JSON.parse(raw);
          } catch {
            parsedErr = null;
          }
          const code = parsedErr?.error?.code;
          const message = parsedErr?.error?.message || raw.slice(0, 200) || `HTTP ${res.statusCode}`;
          const err = new Error(
            `WebSocket handshake rejected with HTTP ${res.statusCode}${code ? ` (${code})` : ''}: ${message}`,
          );
          err.status = res.statusCode;
          err.errorCode = code;
          finishErr(err);
        });
      });

      req.on('upgrade', (res, socket, head) => {
        if (settled) {
          socket.destroy();
          return;
        }
        if (connectTimer) {
          clearTimeout(connectTimer);
          connectTimer = null;
        }
        const accept = res.headers['sec-websocket-accept'];
        if (accept !== expectedAccept) {
          socket.destroy();
          finishErr(new Error('WebSocket handshake failed: invalid Sec-WebSocket-Accept header.'));
          return;
        }

        socketRef = socket;
        socket.setNoDelay?.(true);

        let rxBuf = head && head.length > 0 ? Buffer.from(head) : Buffer.alloc(0);
        let fragOpcode = 0;
        let fragChunks = [];
        let fragTotalBytes = 0;

        const sendJson = (obj) => {
          if (socket.destroyed || settled) return;
          const payload = Buffer.from(JSON.stringify(obj), 'utf8');
          socket.write(encodeClientWsFrame(0x1, payload));
        };

        const handleJsonMessage = (text) => {
          let frame;
          try {
            frame = JSON.parse(text);
          } catch {
            state.errors.push({
              type: 'malformed_json',
              raw: scrubSecrets(text.slice(0, 200), cfg.knownSecrets),
            });
            return;
          }

          if (frame.type === 'ping') {
            state.pingsAnswered += 1;
            sendJson({ type: 'pong' });
            return;
          }
          if (frame.type === 'subscribed') {
            state.subscribed.push({ topic: frame.topic, latest: frame.latest });
            if (
              typeof onSubscribed === 'function' &&
              state.subscribed.length === uniqueTopics.length
            ) {
              Promise.resolve(onSubscribed(state)).catch((cbErr) => finishErr(cbErr));
            }
          } else if (frame.type === 'events') {
            const items = Array.isArray(frame.items) ? frame.items : [];
            state.events.push({
              topic: frame.topic,
              latest: frame.latest,
              items,
            });
            state.totalEventItems += items.length;
          } else if (frame.type === 'resync') {
            state.resyncs.push({ topic: frame.topic });
          } else if (frame.type === 'error') {
            state.errors.push({
              type: 'error',
              message: scrubSecrets(frame.message, cfg.knownSecrets),
            });
          }

          if (typeof stopWhen === 'function' && stopWhen(state, frame)) {
            finishOk('condition_met');
            return;
          }
          const allTopicsAcked =
            state.subscribed.length + state.errors.length >= uniqueTopics.length;
          if (maxEvents > 0 && allTopicsAcked && state.totalEventItems >= maxEvents) {
            finishOk('max_events_reached');
          }
        };

        const drainFrames = () => {
          while (!settled && rxBuf.length >= 2) {
            const parsedFrame = tryDecodeWsFrame(rxBuf);
            if (!parsedFrame) break;
            rxBuf = rxBuf.subarray(parsedFrame.totalBytes);

            const { fin, opcode, payload } = parsedFrame;

            // RFC 6455 §5.5: Control frames (0x8..0xf) must not be fragmented and <= 125 bytes.
            if (opcode >= 0x8) {
              if (!fin || payload.length > 125) {
                finishErr(new Error('WebSocket protocol violation: invalid control frame.'));
                return;
              }
              if (opcode === 0x8) {
                finishOk('server_closed');
                return;
              }
              if (opcode === 0x9) {
                state.pingsAnswered += 1;
                if (!socket.destroyed) {
                  socket.write(encodeClientWsFrame(0xa, payload));
                }
                continue;
              }
              if (opcode === 0xa) {
                continue;
              }
              finishErr(new Error(`Unsupported WebSocket control opcode 0x${opcode.toString(16)}.`));
              return;
            }

            if (opcode === 0x1 || opcode === 0x2) {
              if (fragOpcode !== 0) {
                finishErr(
                  new Error('WebSocket protocol violation: new data frame arrived mid-fragment.'),
                );
                return;
              }
              if (fin) {
                if (opcode === 0x1) {
                  handleJsonMessage(payload.toString('utf8'));
                }
              } else {
                fragOpcode = opcode;
                fragChunks = [payload];
                fragTotalBytes = payload.length;
              }
            } else if (opcode === 0x0) {
              if (fragOpcode === 0) {
                finishErr(
                  new Error('WebSocket protocol violation: unexpected continuation frame.'),
                );
                return;
              }
              fragTotalBytes += payload.length;
              if (fragTotalBytes > MAX_WS_PAYLOAD_BYTES) {
                finishErr(new Error('WebSocket fragmented message exceeded 8 MiB safety limit.'));
                return;
              }
              fragChunks.push(payload);
              if (fin) {
                const full = Buffer.concat(fragChunks, fragTotalBytes);
                const doneOpcode = fragOpcode;
                fragOpcode = 0;
                fragChunks = [];
                fragTotalBytes = 0;
                if (doneOpcode === 0x1) {
                  handleJsonMessage(full.toString('utf8'));
                }
              }
            } else {
              finishErr(new Error(`Unsupported WebSocket data opcode 0x${opcode.toString(16)}.`));
              return;
            }
          }
        };

        const handlePeerDisconnect = (cleanReason) => {
          if (settled) return;
          if (rxBuf.length > 0 || fragOpcode !== 0) {
            finishErr(
              new Error(
                `WebSocket closed abruptly mid-frame (${rxBuf.length} buffered byte(s), fragmented=${fragOpcode !== 0}).`,
              ),
            );
            return;
          }
          finishOk(cleanReason);
        };

        socket.on('data', (chunk) => {
          rxBuf = rxBuf.length === 0 ? chunk : Buffer.concat([rxBuf, chunk]);
          try {
            drainFrames();
          } catch (err) {
            finishErr(err);
          }
        });

        socket.on('error', (err) => {
          finishErr(new Error(`WebSocket stream error: ${err.message}`));
        });

        socket.on('end', () => {
          handlePeerDisconnect('server_eof');
        });

        socket.on('close', () => {
          handlePeerDisconnect('socket_closed');
        });

        // Subscribe to all requested topics immediately upon upgrade.
        for (const topic of uniqueTopics) {
          const subMsg = { type: 'subscribe', topic };
          if (after !== null && after !== undefined) {
            subMsg.after = Number(after);
          }
          sendJson(subMsg);
        }

        durationTimer = setTimeout(() => {
          finishOk('duration_elapsed');
        }, durationMs);
        durationTimer.unref?.();

        // Drain any frames that arrived coalesced in `head`.
        if (rxBuf.length > 0) {
          try {
            drainFrames();
          } catch (err) {
            finishErr(err);
          }
        }
      });

      req.end();
    });
  }

  return {
    config: cfg,
    hasConfiguredAuth: (baseUrl) =>
      hasConfiguredAuth(normalizeBaseUrl(baseUrl, cfg.defaultBaseUrl)),
    normalizeBaseUrl: (baseUrl) => normalizeBaseUrl(baseUrl, cfg.defaultBaseUrl),
    isProtectedHost: (baseUrl) =>
      isProtectedEndpoint(normalizeBaseUrl(baseUrl, cfg.defaultBaseUrl), cfg.protectedHostRules),
    assertHostNotProtected,
    assertActionAllowed,
    scrub: (text) => scrubSecrets(text, cfg.knownSecrets),
    request,
    collectWsEvents,
  };
}

/**
 * Encodes a masked client-to-server RFC 6455 WebSocket frame.
 */
export function encodeClientWsFrame(opcode, payloadBuf) {
  const payload = Buffer.isBuffer(payloadBuf)
    ? payloadBuf
    : Buffer.from(String(payloadBuf), 'utf8');
  const len = payload.length;
  let headerLen;
  if (len < 126) {
    headerLen = 2;
  } else if (len <= 0xffff) {
    headerLen = 4;
  } else {
    headerLen = 10;
  }

  const mask = crypto.randomBytes(4);
  const frame = Buffer.allocUnsafe(headerLen + 4 + len);
  frame[0] = 0x80 | (opcode & 0x0f);

  if (len < 126) {
    frame[1] = 0x80 | len;
  } else if (len <= 0xffff) {
    frame[1] = 0x80 | 126;
    frame.writeUInt16BE(len, 2);
  } else {
    frame[1] = 0x80 | 127;
    frame.writeBigUInt64BE(BigInt(len), 2);
  }

  mask.copy(frame, headerLen);
  const dataOffset = headerLen + 4;
  for (let i = 0; i < len; i += 1) {
    frame[dataOffset + i] = payload[i] ^ mask[i & 3];
  }
  return frame;
}

/**
 * Decodes one RFC 6455 WebSocket frame from `buf`, or returns `null` if incomplete.
 */
export function tryDecodeWsFrame(buf) {
  if (buf.length < 2) return null;
  const b0 = buf[0];
  const b1 = buf[1];
  const fin = (b0 & 0x80) !== 0;
  const opcode = b0 & 0x0f;
  const masked = (b1 & 0x80) !== 0;
  const len7 = b1 & 0x7f;

  let payloadLen = len7;
  let offset = 2;
  if (len7 === 126) {
    if (buf.length < 4) return null;
    payloadLen = buf.readUInt16BE(2);
    offset = 4;
  } else if (len7 === 127) {
    if (buf.length < 10) return null;
    const bigLen = buf.readBigUInt64BE(2);
    if (bigLen > BigInt(MAX_WS_PAYLOAD_BYTES)) {
      throw new Error(`WebSocket frame length ${bigLen} exceeds ${MAX_WS_PAYLOAD_BYTES} byte limit.`);
    }
    payloadLen = Number(bigLen);
    offset = 10;
  } else if (payloadLen > MAX_WS_PAYLOAD_BYTES) {
    throw new Error(`WebSocket frame length ${payloadLen} exceeds ${MAX_WS_PAYLOAD_BYTES} byte limit.`);
  }

  let maskKey = null;
  if (masked) {
    if (buf.length < offset + 4) return null;
    maskKey = buf.subarray(offset, offset + 4);
    offset += 4;
  }

  if (buf.length < offset + payloadLen) return null;
  const rawPayload = buf.subarray(offset, offset + payloadLen);
  let payload;
  if (maskKey) {
    payload = Buffer.allocUnsafe(payloadLen);
    for (let i = 0; i < payloadLen; i += 1) {
      payload[i] = rawPayload[i] ^ maskKey[i & 3];
    }
  } else {
    payload = Buffer.from(rawPayload);
  }

  return {
    fin,
    opcode,
    payload,
    totalBytes: offset + payloadLen,
  };
}
