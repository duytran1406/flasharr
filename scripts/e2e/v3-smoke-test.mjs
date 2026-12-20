#!/usr/bin/env node
/**
 * Flasharr v3.0.0 — Production Smoke, Security Boundary & Restart-Persistence Suite
 *
 * Exercises a real compiled `flasharr` binary against isolated ephemeral directories
 * in `os.tmpdir()` using only built-in Node 22 modules:
 *   - Smoke 1: Cold Boot Latency (< 3000 ms), `/proc/<pid>/status` VmRSS Memory
 *              Benchmark, `/api/health` contract, SPA `/` + `/_app/...` static serving.
 *   - Smoke 2: Security & Auth Boundary Matrix (all 5 PUBLIC_ROUTES, 13+ protected
 *              routes across every subsystem + `/api/ws`, `B-SEC-09` `?apikey=` query
 *              rejection, M10 `Remote-User` zero-spoof fail-closed in `builtin` and
 *              untrusted-peer `hybrid` modes, deleted endpoints, `/api/*` 404 JSON,
 *              and 405 JSON with `Allow` header).
 *   - Smoke 3: First-run setup, settings, AES-256-GCM encrypted plugin secrets
 *              (redacted on read + raw SQLite `.db`/`-wal` byte scan), root folders,
 *              existing-disk movie adoption, graceful `SIGTERM` (< 5000 ms), and
 *              100% state + auth persistence across a second `flasharr` process boot.
 *
 * Usage:
 *   node scripts/e2e/v3-smoke-test.mjs
 *   FLASHARR_BIN=/path/to/flasharr node scripts/e2e/v3-smoke-test.mjs
 */

import assert from 'node:assert/strict';
import { execFileSync, spawn } from 'node:child_process';
import {
  existsSync,
  mkdirSync,
  mkdtempSync,
  readdirSync,
  readFileSync,
  rmSync,
  statSync,
  writeFileSync,
} from 'node:fs';
import net from 'node:net';
import os from 'node:os';
import path from 'node:path';
import { performance } from 'node:perf_hooks';
import { fileURLToPath } from 'node:url';

const __filename = fileURLToPath(import.meta.url);
const __dirname = path.dirname(__filename);
const REPO_ROOT = path.resolve(__dirname, '..', '..');

const ADMIN_USER = 'admin';
const ADMIN_PASS = 'flasharr-v3-smoke-strong-pass-2026!';
const PLAINTEXT_SECRET_CANARY = 'FLASHARR_V3_AES256GCM_SECRET_CANARY_9f8e7d6c5b4a3210';

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

// ============================================================================
// Synthetic Matroska (EBML) 2160p HEVC Sample Builder (Zero External Deps)
// ============================================================================

function ebmlVintSize(len) {
  if (len < 0x7f) return Buffer.from([0x80 | len]);
  if (len < 0x3fff) {
    const val = 0x4000 | len;
    return Buffer.from([(val >> 8) & 0xff, val & 0xff]);
  }
  const val = (0x10000000 | (len & 0x0fffffff)) >>> 0;
  const out = Buffer.alloc(4);
  out.writeUInt32BE(val, 0);
  return out;
}

function ebmlEl(idBytes, payloadBuf) {
  return Buffer.concat([Buffer.from(idBytes), ebmlVintSize(payloadBuf.length), payloadBuf]);
}

function ebmlUint(idBytes, val) {
  let buf;
  if (val <= 0xff) {
    buf = Buffer.from([val]);
  } else if (val <= 0xffff) {
    buf = Buffer.alloc(2);
    buf.writeUInt16BE(val, 0);
  } else {
    buf = Buffer.alloc(4);
    buf.writeUInt32BE(val >>> 0, 0);
  }
  return ebmlEl(idBytes, buf);
}

function buildSampleMkv2160p() {
  const ebmlHeader = ebmlEl(
    [0x1a, 0x45, 0xdf, 0xa3],
    Buffer.concat([
      ebmlUint([0x42, 0x86], 1),
      ebmlEl([0x42, 0x82], Buffer.from('matroska', 'ascii')),
    ]),
  );
  const videoEntry = ebmlEl(
    [0xae],
    Buffer.concat([
      ebmlUint([0x83], 1),
      ebmlEl([0x86], Buffer.from('V_MPEGH/ISO/HEVC', 'ascii')),
      ebmlEl([0xe0], Buffer.concat([ebmlUint([0xb0], 3840), ebmlUint([0xba], 2160)])),
    ]),
  );
  const audioEntry = ebmlEl(
    [0xae],
    Buffer.concat([
      ebmlUint([0x83], 2),
      ebmlEl([0x86], Buffer.from('A_EAC3', 'ascii')),
      ebmlEl([0x22, 0xb5, 0x9c], Buffer.from('eng', 'ascii')),
      ebmlEl([0xe1], ebmlUint([0x9f], 6)),
    ]),
  );
  const tracks = ebmlEl([0x16, 0x54, 0xae, 0x6b], Buffer.concat([videoEntry, audioEntry]));
  const clusterPayload = Buffer.alloc(4096, 0x5a);
  const cluster = ebmlEl([0x1f, 0x43, 0xb6, 0x75], clusterPayload);
  const segment = ebmlEl([0x18, 0x53, 0x80, 0x67], Buffer.concat([tracks, cluster]));
  return Buffer.concat([ebmlHeader, segment]);
}

// ============================================================================
// Binary, Static Assets, Free Port & `/proc/<pid>/status` Helpers
// ============================================================================

function resolveFlasharrBinary() {
  if (process.env.FLASHARR_BIN && process.env.FLASHARR_BIN.trim()) {
    const envBin = path.resolve(process.env.FLASHARR_BIN.trim());
    assert.ok(existsSync(envBin), `FLASHARR_BIN does not exist at ${envBin}`);
    return { binPath: envBin, builtDuringRun: false };
  }
  const localDebugBin = path.join(REPO_ROOT, 'backend', 'target', 'debug', 'flasharr');
  if (existsSync(localDebugBin)) {
    return { binPath: localDebugBin, builtDuringRun: false };
  }
  console.log('[build] Compiling flasharr via cargo build --manifest-path backend/Cargo.toml --bin flasharr ...');
  execFileSync(
    'cargo',
    ['build', '--manifest-path', path.join(REPO_ROOT, 'backend', 'Cargo.toml'), '--bin', 'flasharr'],
    { cwd: REPO_ROOT, stdio: 'inherit' },
  );
  assert.ok(existsSync(localDebugBin), `Expected compiled binary at ${localDebugBin}`);
  return { binPath: localDebugBin, builtDuringRun: true };
}

function findFirstFileRelative(rootDir, currentDir = rootDir) {
  for (const entry of readdirSync(currentDir, { withFileTypes: true })) {
    const full = path.join(currentDir, entry.name);
    if (entry.isDirectory()) {
      const nested = findFirstFileRelative(rootDir, full);
      if (nested) return nested;
    } else if (entry.isFile()) {
      return path.relative(rootDir, full).split(path.sep).join('/');
    }
  }
  return null;
}

function prepareStaticBundle(tempRoot) {
  const builtFrontend = path.join(REPO_ROOT, 'frontend', 'build');
  const builtAppDir = path.join(builtFrontend, '_app');
  if (existsSync(path.join(builtFrontend, 'index.html')) && existsSync(builtAppDir)) {
    const relUnderApp = findFirstFileRelative(builtAppDir);
    if (relUnderApp) {
      const assetRoute = `/_app/${relUnderApp}`;
      const assetDiskPath = path.join(builtAppDir, ...relUnderApp.split('/'));
      return {
        staticDir: builtFrontend,
        assetRoute,
        expectedAssetText: readFileSync(assetDiskPath, 'utf8'),
        synthetic: false,
      };
    }
  }

  const fallbackStatic = path.join(tempRoot, 'static');
  const assetDir = path.join(fallbackStatic, '_app', 'immutable', 'entry');
  mkdirSync(assetDir, { recursive: true });
  writeFileSync(
    path.join(fallbackStatic, 'index.html'),
    '<!doctype html><html lang="en"><head><meta charset="utf-8"><title>Flasharr</title></head><body><div id="app">Flasharr v3 SPA</div></body></html>',
    'utf8',
  );
  const expectedAssetText = 'export const FLASHARR_V3_SMOKE_BUNDLE = Object.freeze({ ok: true });\n';
  writeFileSync(path.join(assetDir, 'app.smoke.js'), expectedAssetText, 'utf8');
  return {
    staticDir: fallbackStatic,
    assetRoute: '/_app/immutable/entry/app.smoke.js',
    expectedAssetText,
    synthetic: true,
  };
}

function findFreePort() {
  return new Promise((resolve, reject) => {
    const srv = net.createServer();
    srv.unref();
    srv.on('error', reject);
    srv.listen(0, '127.0.0.1', () => {
      const addr = srv.address();
      const port = typeof addr === 'object' && addr ? addr.port : 0;
      srv.close((err) => (err ? reject(err) : resolve(port)));
    });
  });
}

function readProcVmRssMiB(pid) {
  const statusPath = `/proc/${pid}/status`;
  assert.ok(existsSync(statusPath), `Expected Linux procfs status file at ${statusPath}`);
  const content = readFileSync(statusPath, 'utf8');
  const match = content.match(/^VmRSS:\s+(\d+)\s+kB$/m);
  assert.ok(match, `Could not parse VmRSS from ${statusPath}`);
  const kib = Number(match[1]);
  assert.ok(Number.isFinite(kib) && kib > 0, `Expected VmRSS > 0 kB, got ${kib}`);
  return {
    vm_rss_kib: kib,
    vm_rss_mib: Number((kib / 1024).toFixed(2)),
  };
}

function scanDirectoryForPlaintextCanaries(dirPath, forbiddenSecrets) {
  const entries = readdirSync(dirPath, { withFileTypes: true });
  const scannedFiles = [];
  for (const entry of entries) {
    const fullPath = path.join(dirPath, entry.name);
    if (entry.isDirectory()) {
      scannedFiles.push(...scanDirectoryForPlaintextCanaries(fullPath, forbiddenSecrets));
      continue;
    }
    if (!entry.isFile()) continue;
    const rawBytes = readFileSync(fullPath);
    scannedFiles.push({ file: entry.name, bytes: rawBytes.length });
    for (const { label, value } of forbiddenSecrets) {
      const needle = Buffer.from(value, 'utf8');
      assert.equal(
        rawBytes.includes(needle),
        false,
        `SECURITY VIOLATION: Plaintext ${label} found inside on-disk file ${fullPath}!`,
      );
    }
  }
  return scannedFiles;
}

// ============================================================================
// Process Lifecycle & HTTP Test Client Helpers
// ============================================================================

// Additive-tolerant: every expected field must match; extra fields are allowed.
function assertSupersetOf(actual, expected, label) {
  for (const [k, v] of Object.entries(expected)) {
    assert.deepEqual(actual?.[k], v, `${label}: field ${k}`);
  }
}

async function spawnFlasharrInstance({
  binPath,
  port,
  dataDir,
  staticDir,
  authMode = 'builtin',
  trustedProxies = '127.0.0.1/32,::1/128',
}) {
  const baseUrl = `http://127.0.0.1:${port}`;
  const state = {
    exited: false,
    code: null,
    signal: null,
    logs: [],
    exitPromise: null,
  };

  const t0 = performance.now();
  const child = spawn(binPath, [], {
    cwd: REPO_ROOT,
    env: {
      ...process.env,
      FLASHARR_PORT: String(port),
      FLASHARR_APPDATA_DIR: dataDir,
      FLASHARR_STATIC_DIR: staticDir,
      FLASHARR_AUTH_MODE: authMode,
      FLASHARR_PROXY_USER_HEADER: 'Remote-User',
      FLASHARR_TRUSTED_PROXIES: trustedProxies,
      FLASHARR_COOKIE_SECURE: 'false',
      RUST_LOG: process.env.RUST_LOG ?? 'info',
    },
    stdio: ['ignore', 'pipe', 'pipe'],
  });

  const pushLog = (chunk) => {
    state.logs.push(chunk.toString('utf8'));
    if (state.logs.length > 200) state.logs.shift();
  };
  child.stdout.on('data', pushLog);
  child.stderr.on('data', pushLog);

  state.exitPromise = new Promise((resolve) => {
    child.on('exit', (code, signal) => {
      state.exited = true;
      state.code = code;
      state.signal = signal;
      resolve({ code, signal });
    });
  });

  const deadline = performance.now() + 10000;
  let healthResponse = null;
  while (performance.now() < deadline) {
    if (state.exited) {
      throw new Error(
        `flasharr exited during startup (code=${state.code}, signal=${state.signal}):\n${state.logs.join('')}`,
      );
    }
    try {
      const res = await fetch(`${baseUrl}/api/health`, {
        signal: AbortSignal.timeout(1000),
      });
      if (res.status === 200) {
        const bootMs = Number((performance.now() - t0).toFixed(2));
        const contentType = res.headers.get('content-type') ?? '';
        const rawText = await res.text();
        healthResponse = {
          status: res.status,
          contentType,
          json: JSON.parse(rawText),
        };
        return { child, state, baseUrl, bootMs, healthResponse };
      }
    } catch {
      // Listener not bound yet.
    }
    await sleep(10);
  }

  throw new Error(`Timed out waiting for ${baseUrl}/api/health:\n${state.logs.join('')}`);
}

async function stopFlasharrGracefully(instance, maxShutdownMs = 5000) {
  if (!instance || instance.state.exited) {
    return { shutdownMs: 0, code: instance?.state.code ?? 0, signal: instance?.state.signal ?? null };
  }
  const t0 = performance.now();
  instance.child.kill('SIGTERM');

  const timeoutOutcome = await Promise.race([
    instance.state.exitPromise.then((res) => ({ timedOut: false, ...res })),
    sleep(maxShutdownMs + 500).then(() => ({ timedOut: true, code: null, signal: null })),
  ]);

  if (timeoutOutcome.timedOut) {
    instance.child.kill('SIGKILL');
    await instance.state.exitPromise;
    throw new Error(
      `flasharr did not exit within ${maxShutdownMs} ms of SIGTERM:\n${instance.state.logs.join('')}`,
    );
  }

  const shutdownMs = Number((performance.now() - t0).toFixed(2));
  return {
    shutdownMs,
    code: timeoutOutcome.code,
    signal: timeoutOutcome.signal,
  };
}

function createHttpClient(baseUrl) {
  let sessionCookie = '';

  async function request(method, routePath, { body, headers = {}, captureCookie = false } = {}) {
    const reqHeaders = { ...headers };
    if (body !== undefined && !reqHeaders['content-type'] && !reqHeaders['Content-Type']) {
      reqHeaders['content-type'] = 'application/json';
    }
    const res = await fetch(`${baseUrl}${routePath}`, {
      method,
      headers: reqHeaders,
      body:
        body === undefined
          ? undefined
          : typeof body === 'string'
            ? body
            : JSON.stringify(body),
      signal: AbortSignal.timeout(10000),
    });

    const setCookie = res.headers.get('set-cookie');
    if (captureCookie && setCookie) {
      sessionCookie = setCookie.split(';')[0].trim();
    }

    const contentType = res.headers.get('content-type') ?? '';
    const rawText = await res.text();
    let json = null;
    if (
      contentType.includes('application/json') ||
      rawText.trim().startsWith('{') ||
      rawText.trim().startsWith('[')
    ) {
      try {
        json = JSON.parse(rawText);
      } catch {
        json = null;
      }
    }
    return {
      status: res.status,
      headers: res.headers,
      contentType,
      rawText,
      json,
      setCookie,
    };
  }

  return {
    request,
    withCookie: (method, routePath, opts = {}) =>
      request(method, routePath, {
        ...opts,
        headers: {
          ...(sessionCookie ? { Cookie: sessionCookie } : {}),
          ...(opts.headers ?? {}),
        },
      }),
    setCookieValue: (cookie) => {
      sessionCookie = cookie;
    },
    getCookieValue: () => sessionCookie,
  };
}

async function assertUnauthWebSocketRejected(wsUrl) {
  await new Promise((resolve, reject) => {
    const ws = new WebSocket(wsUrl);
    const timer = setTimeout(() => {
      try {
        ws.close();
      } catch {
        // Ignore close error on pending socket.
      }
      reject(new Error('Unauthenticated WebSocket upgrade timed out instead of rejecting'));
    }, 5000);

    ws.addEventListener('open', () => {
      clearTimeout(timer);
      ws.close();
      reject(new Error('SECURITY VIOLATION: Unauthenticated /api/ws upgrade opened!'));
    });

    ws.addEventListener('error', () => {
      clearTimeout(timer);
      resolve();
    });

    ws.addEventListener('close', (ev) => {
      clearTimeout(timer);
      if (ev.code === 1000) {
        reject(new Error('Unauthenticated /api/ws closed cleanly with 1000 instead of 401 rejection'));
      } else {
        resolve();
      }
    });
  });
}

// ============================================================================
// Main v3.0.0 Smoke & Persistence Runner
// ============================================================================

async function main() {
  const { binPath, builtDuringRun } = resolveFlasharrBinary();
  const suiteStartedAt = performance.now();

  const tempRoot = mkdtempSync(path.join(os.tmpdir(), 'flasharr-v3-smoke-'));
  const dataDir = path.join(tempRoot, 'data');
  const downloadsDir = path.join(tempRoot, 'downloads');
  const moviesDir = path.join(tempRoot, 'movies');
  const extraMoviesDir = path.join(tempRoot, 'movies-archive');
  const tvDir = path.join(tempRoot, 'tv');
  for (const dir of [dataDir, downloadsDir, moviesDir, extraMoviesDir, tvDir]) {
    mkdirSync(dir, { recursive: true });
  }
  const staticBundle = prepareStaticBundle(tempRoot);

  const metrics = {
    binary: binPath,
    built_during_run: builtDuringRun,
    version: null,
    commit: null,
    cold_boot_ms: null,
    idle_rss_mib: null,
    active_rss_mib: null,
    sigterm_shutdown_ms: null,
    warm_restart_ms: null,
    restart_rss_mib: null,
    second_sigterm_shutdown_ms: null,
    public_routes_verified: 0,
    protected_routes_verified: 0,
    sqlite_files_scanned: 0,
    total_suite_ms: null,
  };

  let activeInstance = null;

  const runStage = async (num, title, fn) => {
    const t0 = performance.now();
    const detail = await fn();
    const elapsedMs = Number((performance.now() - t0).toFixed(1));
    console.log(`PASS [Smoke ${num}/3] ${title} (${elapsedMs} ms)${detail ? ` — ${detail}` : ''}`);
  };

  try {
    // ========================================================================
    // Smoke 1 — Cold Boot Latency & Memory Benchmark
    // ========================================================================
    let client1 = null;
    let port1 = 0;

    await runStage(1, 'Cold Boot Latency, Idle VmRSS Memory & Static SPA/Asset Serving', async () => {
      port1 = await findFreePort();
      activeInstance = await spawnFlasharrInstance({
        binPath,
        port: port1,
        dataDir,
        staticDir: staticBundle.staticDir,
        authMode: 'builtin',
        trustedProxies: '127.0.0.1/32,::1/128',
      });

      metrics.cold_boot_ms = activeInstance.bootMs;
      assert.ok(
        activeInstance.bootMs < 3000,
        `Cold boot latency ${activeInstance.bootMs} ms exceeded 3000 ms budget`,
      );

      const rss = readProcVmRssMiB(activeInstance.child.pid);
      metrics.idle_rss_mib = rss.vm_rss_mib;
      assert.ok(
        rss.vm_rss_mib > 0 && rss.vm_rss_mib < 512,
        `Unexpected idle VmRSS ${rss.vm_rss_mib} MiB`,
      );

      // Verify `/api/health` JSON shape & version stamp.
      const { healthResponse } = activeInstance;
      assert.equal(healthResponse.status, 200);
      assert.ok(
        healthResponse.contentType.includes('application/json'),
        `Expected JSON content-type on /api/health, got ${healthResponse.contentType}`,
      );
      const healthKeys = Object.keys(healthResponse.json ?? {}).sort();
      assert.deepEqual(healthKeys, ['built_at', 'commit', 'status', 'version']);
      assert.equal(healthResponse.json.status, 'ok');
      assert.match(
        healthResponse.json.version,
        /^\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?$/,
        `Expected SemVer version in /api/health, got ${healthResponse.json.version}`,
      );
      assert.ok(
        typeof healthResponse.json.commit === 'string' && healthResponse.json.commit.length > 0,
        'Expected non-empty commit field in /api/health',
      );
      assert.ok(
        typeof healthResponse.json.built_at === 'string' && healthResponse.json.built_at.length > 0,
        'Expected non-empty built_at field in /api/health',
      );
      metrics.version = healthResponse.json.version;
      metrics.commit = healthResponse.json.commit;

      // Verify secret.key was auto-created on first start with 0600 permissions.
      const secretKeyPath = path.join(dataDir, 'secret.key');
      assert.ok(existsSync(secretKeyPath), 'Expected data_dir/secret.key to be created on cold boot');
      const secretKeyStat = statSync(secretKeyPath);
      assert.equal(secretKeyStat.size, 32, 'secret.key must be 32 raw random bytes');
      assert.equal(
        secretKeyStat.mode & 0o777,
        0o600,
        `secret.key mode must be 0600, got 0${(secretKeyStat.mode & 0o777).toString(8)}`,
      );

      client1 = createHttpClient(activeInstance.baseUrl);

      // Verify SPA `/` (`text/html`), deep SPA route fallback, and `/_app/...` static asset serving.
      const spaRoot = await client1.request('GET', '/');
      assert.equal(spaRoot.status, 200, 'GET / must return 200');
      assert.ok(
        spaRoot.contentType.includes('text/html'),
        `GET / must serve text/html, got ${spaRoot.contentType}`,
      );
      assert.match(spaRoot.rawText, /<html/i, 'GET / body must contain HTML document');

      const spaDeepRoute = await client1.request('GET', '/library');
      assert.equal(spaDeepRoute.status, 200, 'Client-side SPA route /library must return 200');
      assert.ok(spaDeepRoute.contentType.includes('text/html'));

      const staticAsset = await client1.request('GET', staticBundle.assetRoute);
      assert.equal(
        staticAsset.status,
        200,
        `GET ${staticBundle.assetRoute} must return 200`,
      );
      assert.ok(
        !staticAsset.contentType.includes('text/html'),
        `Static asset ${staticBundle.assetRoute} must not fall back to text/html (got ${staticAsset.contentType})`,
      );
      assert.equal(
        staticAsset.rawText,
        staticBundle.expectedAssetText,
        `Static asset body mismatch for ${staticBundle.assetRoute}`,
      );

      return `cold_boot=${metrics.cold_boot_ms} ms (<3000 ms), idle_rss=${metrics.idle_rss_mib} MiB, version=${metrics.version}`;
    });

    // ========================================================================
    // Smoke 2 — Security & Auth Boundary Matrix
    // ========================================================================
    await runStage(2, 'Security & Auth Boundary Matrix', async () => {
      // 1) All 5 PUBLIC_ROUTES answer without a session (`session_required` never returned).
      const healthPub = await client1.request('GET', '/api/health');
      assert.equal(healthPub.status, 200);
      assert.equal(healthPub.json?.status, 'ok');

      const capsPub = await client1.request('GET', '/api/capabilities');
      assert.equal(capsPub.status, 200);
      assert.ok(Array.isArray(capsPub.json?.features), 'GET /api/capabilities must return features[]');

      const setupStatusPub = await client1.request('GET', '/api/setup/status');
      assert.equal(setupStatusPub.status, 200);
      assert.equal(setupStatusPub.json?.setup_needed, true);

      const loginPub = await client1.request('POST', '/api/auth/login', {
        body: { username: 'nobody', password: 'wrong-password-12345' },
      });
      assert.equal(loginPub.status, 401);
      assert.notEqual(
        loginPub.json?.error?.code,
        'session_required',
        'POST /api/auth/login is public and must return invalid_credentials, not session_required',
      );

      // Probe POST /api/setup with empty body `{}`: reaches setup handler (400 bad_request, not 401 session_required)
      // without creating an admin user yet.
      const setupProbePub = await client1.request('POST', '/api/setup', { body: {} });
      assert.equal(
        setupProbePub.status,
        400,
        `POST /api/setup with {} must reach public handler (400), got ${setupProbePub.status}`,
      );
      assert.equal(setupProbePub.json?.error?.code, 'bad_request');
      metrics.public_routes_verified = 5;

      // 2) Representative protected routes across every subsystem return 401 JSON (`session_required`).
      const protectedMatrix = [
        ['GET', '/api/acquisitions', undefined],
        ['POST', '/api/searches', { query: 'Inception' }],
        ['GET', '/api/searches/smoke-id', undefined],
        ['GET', '/api/library/movies', undefined],
        [
          'POST',
          '/api/library/migrate/arr/preview',
          { kind: 'radarr', url: 'http://127.0.0.1:7878', api_key: 'k' },
        ],
        ['POST', '/api/library/scan', { kind: 'all' }],
        ['POST', '/api/subtitles/search', { file_id: 1, languages: ['en'] }],
        ['GET', '/api/arr/tasks', undefined],
        ['GET', '/api/system/logs', undefined],
        ['GET', '/api/system/storage', undefined],
        ['GET', '/api/settings/downloads', undefined],
        ['PUT', '/api/settings/downloads', {}],
        ['GET', '/api/plugin-instances', undefined],
        ['POST', '/api/plugin-instances', {}],
        ['GET', '/api/auth/config', undefined],
        ['GET', '/api/ws', undefined],
      ];

      for (const [method, routePath, body] of protectedMatrix) {
        const res = await client1.request(method, routePath, { body });
        assert.equal(
          res.status,
          401,
          `Protected route ${method} ${routePath} must return 401 when unauthenticated, got ${res.status}`,
        );
        assert.ok(
          res.contentType.includes('application/json'),
          `Protected route ${method} ${routePath} 401 must be application/json, got ${res.contentType}`,
        );
        assert.equal(
          res.json?.error?.code,
          'session_required',
          `Protected route ${method} ${routePath} must return error.code='session_required', got ${res.rawText}`,
        );
      }

      // Also verify real WebSocket upgrade handshake to `/api/ws` is rejected without session.
      await assertUnauthWebSocketRejected(`ws://127.0.0.1:${port1}/api/ws`);
      metrics.protected_routes_verified = protectedMatrix.length;

      // 3) Query-string `?apikey=...` on `/api/*` is rejected (`401`, `B-SEC-09`).
      for (const queryLeakPath of [
        '/api/acquisitions?apikey=legacy-query-secret',
        '/api/system/logs?apikey=legacy-query-secret',
        '/api/library/movies?api_key=legacy-query-secret',
      ]) {
        const res = await client1.request('GET', queryLeakPath);
        assert.equal(res.status, 401, `Query-string API key on ${queryLeakPath} must be rejected (401)`);
        assert.equal(res.json?.error?.code, 'session_required');
      }

      // 4) M10 zero-spoof fail-closed in `builtin` mode (even when peer IP matches `127.0.0.1/32`).
      for (const spoofTarget of ['/api/auth/config', '/api/auth/me', '/api/acquisitions']) {
        const spoofRes = await client1.request('GET', spoofTarget, {
          headers: {
            'Remote-User': ADMIN_USER,
            'X-Forwarded-User': ADMIN_USER,
          },
        });
        assert.equal(
          spoofRes.status,
          401,
          `FLASHARR_AUTH_MODE=builtin must reject Remote-User header on ${spoofTarget}`,
        );
        assert.equal(spoofRes.json?.error?.code, 'session_required');
      }

      // 5) Deleted endpoints, unknown `/api/unknown-path` (404 JSON, never HTML), and wrong verb 405 JSON + Allow.
      for (const [method, deletedApiRoute] of [
        ['GET', '/api/indexer?t=caps'],
        ['GET', '/api/hooks/library'],
        ['POST', '/api/hooks/library'],
        ['GET', '/api/unknown-path'],
      ]) {
        const res = await client1.request(method, deletedApiRoute, {
          headers: { 'X-Api-Key': 'any-legacy-key' },
        });
        assert.equal(res.status, 404, `${method} ${deletedApiRoute} must return 404`);
        assert.ok(
          res.contentType.includes('application/json'),
          `${method} ${deletedApiRoute} must return application/json (never SPA HTML), got ${res.contentType}`,
        );
        assert.equal(res.json?.error?.code, 'not_found');
      }

      // Deleted non-`/api` legacy emulation paths (`/newznab/api`, `/sabnzbd/api`) must never expose
      // Newznab XML or SABnzbd JSON endpoints (404/405 on POST; 404 or SPA HTML fallback on GET).
      for (const legacyEmulationPath of ['/newznab/api?t=caps', '/sabnzbd/api?mode=version']) {
        const postRes = await client1.request('POST', legacyEmulationPath);
        assert.ok(
          postRes.status === 404 || postRes.status === 405,
          `POST ${legacyEmulationPath} must return 404 or 405, got ${postRes.status}`,
        );
        const getRes = await client1.request('GET', legacyEmulationPath);
        assert.ok(
          getRes.status === 404 || getRes.status === 200,
          `GET ${legacyEmulationPath} returned unexpected status ${getRes.status}`,
        );
        if (getRes.status === 200) {
          assert.ok(
            getRes.contentType.includes('text/html'),
            `GET ${legacyEmulationPath} must never serve XML/JSON emulation (got ${getRes.contentType})`,
          );
          assert.ok(
            !getRes.rawText.includes('<caps') &&
              !getRes.rawText.includes('<rss') &&
              !getRes.rawText.includes('nzo_ids'),
            `${legacyEmulationPath} leaked legacy emulation payload`,
          );
        }
      }

      const wrongVerb = await client1.request('DELETE', '/api/health');
      assert.equal(wrongVerb.status, 405, 'DELETE /api/health must return 405 Method Not Allowed');
      assert.ok(
        wrongVerb.contentType.includes('application/json'),
        `405 response must be application/json, got ${wrongVerb.contentType}`,
      );
      assert.equal(wrongVerb.json?.error?.code, 'method_not_allowed');
      const allowHeader = wrongVerb.headers.get('allow') ?? '';
      assert.ok(
        allowHeader.toUpperCase().includes('GET'),
        `405 response must carry Allow header advertising GET, got '${allowHeader}'`,
      );

      return `${metrics.public_routes_verified} public + ${metrics.protected_routes_verified} protected routes, B-SEC-09, M10 zero-spoof, 404/405 JSON verified`;
    });

    // ========================================================================
    // Smoke 3 — Graceful `SIGTERM` Shutdown & Full Restart Persistence
    // ========================================================================
    await runStage(3, 'Graceful SIGTERM Shutdown, Disk Secret Encryption & Full Restart Persistence', async () => {
      // 1) Complete `POST /api/setup` and capture both admin API key and session cookie.
      const setupRes = await client1.request('POST', '/api/setup', {
        body: { username: ADMIN_USER, password: ADMIN_PASS },
        captureCookie: true,
      });
      assert.equal(setupRes.status, 200, `POST /api/setup failed: ${setupRes.rawText}`);
      assert.equal(setupRes.json?.user?.username, ADMIN_USER);
      const adminApiKey = setupRes.json?.api_key ?? '';
      assert.ok(adminApiKey.length >= 16, 'Setup must return a strong one-time API key');
      const savedSessionCookie = client1.getCookieValue();
      assert.ok(
        savedSessionCookie.startsWith('flasharr_session='),
        `Expected flasharr_session cookie, got '${savedSessionCookie}'`,
      );
      assert.match(setupRes.setCookie ?? '', /HttpOnly/i, 'Session cookie must be HttpOnly');

      // Re-verify B-SEC-09 using the REAL valid admin API key in `?apikey=...`: must STILL be 401!
      const realKeyInQuery = await client1.request(
        'GET',
        `/api/acquisitions?apikey=${encodeURIComponent(adminApiKey)}`,
      );
      assert.equal(
        realKeyInQuery.status,
        401,
        'B-SEC-09: even a valid API key in ?apikey= query string must be rejected with 401',
      );
      assert.equal(realKeyInQuery.json?.error?.code, 'session_required');

      // Verify header X-Api-Key works immediately.
      const keyCheck1 = await client1.request('GET', '/api/auth/me', {
        headers: { 'X-Api-Key': adminApiKey },
      });
      assert.equal(keyCheck1.status, 200);
      assert.equal(keyCheck1.json?.user?.username, ADMIN_USER);

      // 2) Configure `PUT /api/settings/downloads` and `PUT /api/settings/library`.
      const expectedDownloadsSettings = {
        download_root: downloadsDir,
        max_concurrent: 5,
        speed_limit_kib: 16384,
        segments_per_file: 6,
        max_reassign_kib: 512,
        auto_speed_up: true,
      };
      const putDl = await client1.withCookie('PUT', '/api/settings/downloads', {
        body: expectedDownloadsSettings,
      });
      assert.equal(putDl.status, 200, `PUT /api/settings/downloads: ${putDl.rawText}`);
      assertSupersetOf(putDl.json, expectedDownloadsSettings, 'PUT downloads');
      for (const k of ['seed_ratio_limit', 'seed_time_minutes', 'cleanup_staging_on_seed_stop']) {
        assert.ok(k in putDl.json, `DownloadSettings must expose ${k}`);
      }

      const expectedLibrarySettings = {
        movies_root: moviesDir,
        series_root: tvDir,
        link_kind: 'hardlink',
        symlink_real_base: null,
      };
      const putLib = await client1.withCookie('PUT', '/api/settings/library', {
        body: expectedLibrarySettings,
      });
      assert.equal(putLib.status, 200, `PUT /api/settings/library: ${putLib.rawText}`);
      assert.deepEqual(putLib.json, expectedLibrarySettings);

      // 3) Create an encrypted plugin instance (`POST /api/plugin-instances`) with secret key.
      const createPlugin = await client1.withCookie('POST', '/api/plugin-instances', {
        body: {
          plugin: 'subdl',
          name: 'Smoke Encrypted Subdl',
          enabled: false,
          settings: {
            url: 'http://127.0.0.1:9',
            download_url: 'http://127.0.0.1:9',
          },
          secrets: {
            api_key: PLAINTEXT_SECRET_CANARY,
          },
        },
      });
      assert.equal(
        createPlugin.status,
        201,
        `POST /api/plugin-instances failed: ${createPlugin.rawText}`,
      );
      const pluginInstanceId = createPlugin.json?.id;
      assert.ok(typeof pluginInstanceId === 'string' && pluginInstanceId.length > 0);
      assert.equal(
        createPlugin.rawText.includes(PLAINTEXT_SECRET_CANARY),
        false,
        'POST /api/plugin-instances response must redact raw secret value',
      );
      assert.deepEqual(createPlugin.json?.secrets, [{ name: 'api_key', set: true }]);

      // Assert `GET /api/plugin-instances` and `GET /api/plugin-instances/:id` omit/redact the secret.
      const listPlugins1 = await client1.withCookie('GET', '/api/plugin-instances');
      assert.equal(listPlugins1.status, 200);
      assert.equal(
        listPlugins1.rawText.includes(PLAINTEXT_SECRET_CANARY),
        false,
        'GET /api/plugin-instances must never expose plaintext secret value',
      );
      const createdView1 = listPlugins1.json?.find((item) => item.id === pluginInstanceId);
      assert.ok(createdView1, 'Created plugin instance must appear in GET /api/plugin-instances');
      assert.deepEqual(createdView1.secrets, [{ name: 'api_key', set: true }]);

      const getPlugin1 = await client1.withCookie('GET', `/api/plugin-instances/${pluginInstanceId}`);
      assert.equal(getPlugin1.status, 200);
      assert.equal(getPlugin1.rawText.includes(PLAINTEXT_SECRET_CANARY), false);

      // Scan raw SQLite DB & WAL bytes on disk while active: plaintext secret, password & API key must NEVER appear!
      const forbiddenOnDisk = [
        { label: 'plugin secret canary', value: PLAINTEXT_SECRET_CANARY },
        { label: 'admin password', value: ADMIN_PASS },
        { label: 'admin API key', value: adminApiKey },
      ];
      const scannedBeforeStop = scanDirectoryForPlaintextCanaries(dataDir, forbiddenOnDisk);
      assert.ok(
        scannedBeforeStop.some((f) => f.file === 'flasharr.db' && f.bytes > 0),
        'Expected non-empty flasharr.db in data_dir',
      );

      // 4) Add an explicit root folder via `POST /api/arr/config/root-folders`.
      const addRootRes = await client1.withCookie(
        'POST',
        '/api/arr/config/root-folders?library=radarr',
        { body: { path: extraMoviesDir } },
      );
      assert.equal(
        addRootRes.status,
        200,
        `POST /api/arr/config/root-folders failed: ${addRootRes.rawText}`,
      );
      assert.equal(addRootRes.json?.path, extraMoviesDir);

      // 5) Seed a sample 2160p HEVC MKV movie on disk and adopt via `POST /api/library/scan`.
      const inceptionDir = path.join(moviesDir, 'Inception (2010)');
      mkdirSync(inceptionDir, { recursive: true });
      writeFileSync(path.join(inceptionDir, 'Inception (2010).mkv'), buildSampleMkv2160p());

      const scanRes = await client1.withCookie('POST', '/api/library/scan', {
        body: { kind: 'all' },
      });
      assert.equal(scanRes.status, 200, `POST /api/library/scan failed: ${scanRes.rawText}`);
      assert.equal(scanRes.json?.movies_adopted, 1, 'Expected 1 movie adopted from disk');
      assert.equal(scanRes.json?.files_adopted, 1, 'Expected 1 video file adopted from disk');

      metrics.active_rss_mib = readProcVmRssMiB(activeInstance.child.pid).vm_rss_mib;

      // 6) Send `SIGTERM` to `flasharr` and assert clean exit within `< 5000 ms`.
      const stop1 = await stopFlasharrGracefully(activeInstance, 5000);
      activeInstance = null;
      metrics.sigterm_shutdown_ms = stop1.shutdownMs;
      assert.ok(
        stop1.shutdownMs < 5000,
        `SIGTERM shutdown took ${stop1.shutdownMs} ms (budget < 5000 ms)`,
      );
      assert.equal(
        stop1.code,
        0,
        `Expected clean exit code 0 on SIGTERM, got code=${stop1.code} signal=${stop1.signal}`,
      );

      // Re-scan SQLite `.db` and `-wal` files after graceful shutdown / WAL flush.
      const scannedAfterStop = scanDirectoryForPlaintextCanaries(dataDir, forbiddenOnDisk);
      metrics.sqlite_files_scanned = scannedAfterStop.length;

      // 7) Spawn a SECOND `flasharr` instance pointed at the SAME `data_dir`.
      //    Configure `FLASHARR_AUTH_MODE=hybrid` with a non-matching `FLASHARR_TRUSTED_PROXIES`
      //    (`10.254.254.1/32`) so we ALSO verify M10 untrusted-peer `Remote-User` rejection!
      const port2 = await findFreePort();
      activeInstance = await spawnFlasharrInstance({
        binPath,
        port: port2,
        dataDir,
        staticDir: staticBundle.staticDir,
        authMode: 'hybrid',
        trustedProxies: '10.254.254.1/32',
      });
      metrics.warm_restart_ms = activeInstance.bootMs;
      assert.ok(
        activeInstance.bootMs < 3000,
        `Warm restart boot ${activeInstance.bootMs} ms exceeded 3000 ms budget`,
      );
      metrics.restart_rss_mib = readProcVmRssMiB(activeInstance.child.pid).vm_rss_mib;

      const client2 = createHttpClient(activeInstance.baseUrl);

      // Verify M10 zero-spoof fail-closed when `FLASHARR_TRUSTED_PROXIES` does NOT match peer IP
      // (`127.0.0.1`), even if attacker also forges `X-Forwarded-For` and `X-Real-IP`!
      const untrustedPeerSpoof = await client2.request('GET', '/api/auth/me', {
        headers: {
          'Remote-User': ADMIN_USER,
          'X-Forwarded-For': '10.254.254.1',
          'X-Real-IP': '10.254.254.1',
        },
      });
      assert.equal(
        untrustedPeerSpoof.status,
        401,
        'Untrusted peer IP with Remote-User + forged X-Forwarded-For must fail closed with 401',
      );
      assert.equal(untrustedPeerSpoof.json?.error?.code, 'session_required');

      // 8) Assert full persistence across restart!
      const setupStatusAfter = await client2.request('GET', '/api/setup/status');
      assert.equal(setupStatusAfter.status, 200);
      assert.equal(
        setupStatusAfter.json?.setup_needed,
        false,
        'Setup state must persist across restart (setup_needed=false)',
      );

      const repeatSetupAfter = await client2.request('POST', '/api/setup', {
        body: { username: 'attacker', password: 'attacker-password-123456' },
      });
      assert.equal(
        repeatSetupAfter.status,
        404,
        'POST /api/setup must refuse re-run after restart with 404',
      );
      assert.equal(repeatSetupAfter.json?.error?.code, 'not_found');

      // Previous `X-Api-Key` header still authenticates!
      const apiKeyMeAfter = await client2.request('GET', '/api/auth/me', {
        headers: { 'X-Api-Key': adminApiKey },
      });
      assert.equal(apiKeyMeAfter.status, 200, 'Persisted X-Api-Key must authenticate after restart');
      assert.equal(apiKeyMeAfter.json?.user?.username, ADMIN_USER);

      // Previous `flasharr_session` cookie still authenticates!
      client2.setCookieValue(savedSessionCookie);
      const cookieMeAfter = await client2.withCookie('GET', '/api/auth/me');
      assert.equal(
        cookieMeAfter.status,
        200,
        'Persisted flasharr_session cookie must authenticate after restart',
      );
      assert.equal(cookieMeAfter.json?.user?.username, ADMIN_USER);

      // Download & library settings persisted intact.
      const getDlAfter = await client2.withCookie('GET', '/api/settings/downloads');
      assert.equal(getDlAfter.status, 200);
      assertSupersetOf(getDlAfter.json, expectedDownloadsSettings, 'GET downloads after restart');
      assert.deepEqual(getDlAfter.json, putDl.json);

      const getLibAfter = await client2.withCookie('GET', '/api/settings/library');
      assert.equal(getLibAfter.status, 200);
      assert.deepEqual(getLibAfter.json, expectedLibrarySettings);

      // Encrypted plugin instance & AES-256-GCM secret (`set: true`, decrypted via `secret.key`) persisted intact.
      const listPluginsAfter = await client2.withCookie('GET', '/api/plugin-instances');
      assert.equal(listPluginsAfter.status, 200);
      assert.equal(listPluginsAfter.rawText.includes(PLAINTEXT_SECRET_CANARY), false);
      const persistedPlugin = listPluginsAfter.json?.find((item) => item.id === pluginInstanceId);
      assert.ok(persistedPlugin, 'Encrypted plugin instance must persist across restart');
      assert.equal(persistedPlugin.name, 'Smoke Encrypted Subdl');
      assert.equal(persistedPlugin.plugin, 'subdl');
      assert.deepEqual(
        persistedPlugin.secrets,
        [{ name: 'api_key', set: true }],
        'Encrypted secret must decrypt cleanly via persisted secret.key (set: true)',
      );

      // Root folders persisted intact.
      const rootsAfter = await client2.withCookie('GET', '/api/arr/config/root-folders?library=radarr');
      assert.equal(rootsAfter.status, 200);
      const rootPathsAfter = new Set((rootsAfter.json ?? []).map((r) => r.path));
      assert.ok(rootPathsAfter.has(moviesDir), `Expected ${moviesDir} in persisted root folders`);
      assert.ok(
        rootPathsAfter.has(extraMoviesDir),
        `Expected ${extraMoviesDir} in persisted root folders`,
      );

      // Adopted movie persisted intact in `/api/library/movies` without re-scanning.
      const moviesAfter = await client2.withCookie('GET', '/api/library/movies');
      assert.equal(moviesAfter.status, 200);
      assert.equal(moviesAfter.json?.total, 1, 'Expected 1 persisted movie in /api/library/movies');
      const persistedInception = moviesAfter.json?.items?.find((m) => m.title === 'Inception');
      assert.ok(persistedInception, 'Adopted movie Inception must persist across restart');
      assert.equal(persistedInception.year, 2010);
      assert.equal(persistedInception.has_file, true);

      // Cleanly shut down the second instance via SIGTERM as well.
      const stop2 = await stopFlasharrGracefully(activeInstance, 5000);
      activeInstance = null;
      metrics.second_sigterm_shutdown_ms = stop2.shutdownMs;
      assert.equal(stop2.code, 0);

      return `sigterm=${metrics.sigterm_shutdown_ms} ms (<5000 ms), warm_restart=${metrics.warm_restart_ms} ms, restart_rss=${metrics.restart_rss_mib} MiB, 100% state persisted`;
    });

    metrics.total_suite_ms = Number((performance.now() - suiteStartedAt).toFixed(2));
    if (!builtDuringRun) {
      assert.ok(
        metrics.total_suite_ms < 15000,
        `Smoke suite runtime ${metrics.total_suite_ms} ms exceeded 15000 ms budget`,
      );
    }

    console.log('\n[v3-smoke-metrics]');
    console.log(JSON.stringify(metrics, null, 2));
    console.log(
      `\nALL 3 FLASHARR v3 SMOKE SUITES PASSED in ${metrics.total_suite_ms} ms (cold_boot=${metrics.cold_boot_ms} ms, idle_rss=${metrics.idle_rss_mib} MiB, sigterm=${metrics.sigterm_shutdown_ms} ms).`,
    );
  } finally {
    if (activeInstance && !activeInstance.state.exited) {
      try {
        activeInstance.child.kill('SIGTERM');
        await Promise.race([activeInstance.state.exitPromise, sleep(2000)]);
      } catch {
        // Ignore cleanup errors.
      }
      if (!activeInstance.state.exited) {
        try {
          activeInstance.child.kill('SIGKILL');
        } catch {
          // Ignore.
        }
      }
    }
    rmSync(tempRoot, { recursive: true, force: true });
  }
}

main().catch((err) => {
  console.error('\nFLASHARR v3 SMOKE SUITE FAILED:', err?.stack ?? err);
  process.exit(1);
});
