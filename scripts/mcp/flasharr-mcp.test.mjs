/**
 * Comprehensive unit, protocol, TLS/WebSocket, mock-upstream, and real-binary test suite for `flasharr-mcp`.
 *
 * Run with:
 *   node --test scripts/mcp/flasharr-mcp.test.mjs
 */

import assert from 'node:assert/strict';
import { execFileSync, spawn } from 'node:child_process';
import crypto from 'node:crypto';
import { PassThrough } from 'node:stream';
import fs from 'node:fs';
import http from 'node:http';
import https from 'node:https';
import net from 'node:net';
import os from 'node:os';
import path from 'node:path';
import test from 'node:test';
import { fileURLToPath } from 'node:url';

import {
  canonicalizeHostname,
  createFlasharrClient,
  isProtectedEndpoint,
  normalizeBaseUrl,
  parseProtectedHostRule,
  scrubSecrets,
  tryDecodeWsFrame,
} from './client.mjs';
import {
  analyzeAcquisitions,
  buildHealthIncidents,
  normalizeLogMessage,
  summarizeDubbingReviewItems,
  summarizeLogPatterns,
} from './diagnostics.mjs';
import {
  createFlasharrMcpServer,
  createStdioFrameParser,
  encodeStdioFrame,
  startStdioServer,
} from './flasharr-mcp.mjs';
import { lintFrontendFile, stripAnsi } from './tools-local.mjs';

const __filename = fileURLToPath(import.meta.url);
const __dirname = path.dirname(__filename);
const MCP_SCRIPT = path.join(__dirname, 'flasharr-mcp.mjs');
const WS_GUID = '258EAFA5-E914-47DA-95CA-C5AB0DC85B11';

function encodeServerWsFrame(opcode, payloadBuf, fin = true) {
  const payload = Buffer.isBuffer(payloadBuf)
    ? payloadBuf
    : Buffer.from(String(payloadBuf), 'utf8');
  const len = payload.length;
  let header;
  if (len < 126) {
    header = Buffer.from([(fin ? 0x80 : 0x00) | opcode, len]);
  } else if (len <= 0xffff) {
    header = Buffer.alloc(4);
    header[0] = (fin ? 0x80 : 0x00) | opcode;
    header[1] = 126;
    header.writeUInt16BE(len, 2);
  } else {
    header = Buffer.alloc(10);
    header[0] = (fin ? 0x80 : 0x00) | opcode;
    header[1] = 127;
    header.writeBigUInt64BE(BigInt(len), 2);
  }
  return Buffer.concat([header, payload]);
}

async function startMockFlasharrV3({
  apiKey = 'test-flasharr-v3-secret-key-9999',
  sessionToken = 'sess_lazy_token_88887777',
  tls = null,
} = {}) {
  const stats = {
    requests: [],
    wsConnections: 0,
    wsPongs: 0,
    wsControlPongs: 0,
    wsSubscribes: [],
    activeSearchWatchers: new Map(),
    deletedSearches: [],
    tasksRun: [],
    pausedAcquisitions: [],
    liveDoctorCalls: 0,
    batchRetries: [],
    fileImportRetries: [],
  };

  const sendJson = (res, status, body, extraHeaders = {}) => {
    const raw = JSON.stringify(body);
    res.writeHead(status, {
      'Content-Type': 'application/json',
      'Content-Length': String(Buffer.byteLength(raw)),
      ...extraHeaders,
    });
    res.end(raw);
  };

  const requestHandler = (req, res) => {
    const parsed = new URL(req.url || '/', 'http://127.0.0.1');
    const pathname = parsed.pathname;
    stats.requests.push({
      method: req.method,
      path: pathname,
      query: parsed.search,
      headers: req.headers,
    });

    if (req.method === 'POST' && pathname === '/api/auth/login') {
      // Emit a reverse-proxy Set-Cookie BEFORE flasharr_session to test multi-cookie extraction.
      res.writeHead(200, {
        'Content-Type': 'application/json',
        'Set-Cookie': [
          '__proxy_ sticky=abc123; Path=/; HttpOnly',
          `flasharr_session=${sessionToken}; Path=/; HttpOnly; SameSite=Lax`,
        ],
      });
      res.end(JSON.stringify({ user: { id: 1, username: 'admin' } }));
      return;
    }

    const isPublic =
      (req.method === 'GET' && pathname === '/api/health') ||
      (req.method === 'GET' && pathname === '/api/capabilities') ||
      (req.method === 'GET' && pathname === '/api/setup/status') ||
      !pathname.startsWith('/api');

    const cookieHeader = String(req.headers.cookie || '');
    const authed =
      req.headers['x-api-key'] === apiKey ||
      cookieHeader.includes(`flasharr_session=${sessionToken}`);

    if (!isPublic && pathname.startsWith('/api/')) {
      const knownPrefixes = [
        '/api/system/',
        '/api/arr/',
        '/api/library/',
        '/api/discovery/',
        '/api/searches',
        '/api/acquisitions',
        '/api/plugins',
        '/api/plugin-instances',
        '/api/providers/',
        '/api/catalog/',
        '/api/alerts/',
        '/api/settings/',
        '/api/dubbing/',
        '/api/subtitles/',
      ];
      if (!knownPrefixes.some((p) => pathname.startsWith(p))) {
        sendJson(res, 404, { error: { code: 'not_found', message: 'No such API endpoint.' } });
        return;
      }

      if (!authed) {
        sendJson(res, 401, {
          error: { code: 'session_required', message: 'Authentication required.' },
        });
        return;
      }
    }

    if (req.method === 'GET' && !pathname.startsWith('/api')) {
      const html =
        '<!doctype html><html><head><title>Flasharr Cyber-Dark</title>' +
        '<link rel="stylesheet" href="/_app/immutable/assets/0.css">' +
        '<script type="module" src="/_app/immutable/entry/start.js"></script>' +
        '</head><body><div id="app"></div></body></html>';
      res.writeHead(200, { 'Content-Type': 'text/html; charset=utf-8' });
      res.end(html);
      return;
    }

    if (req.method === 'GET' && pathname === '/api/health') {
      sendJson(res, 200, { status: 'ok', version: '3.0.0', commit: 'mock7f2' });
      return;
    }
    if (req.method === 'GET' && pathname === '/api/capabilities') {
      sendJson(res, 200, {
        features: [
          'auth',
          'settings',
          'plugins',
          'acquisitions',
          'catalog',
          'search',
          'library',
          'discovery',
          'dubbing',
        ],
      });
      return;
    }
    if (req.method === 'GET' && pathname === '/api/setup/status') {
      sendJson(res, 200, { setup_needed: false });
      return;
    }
    if (req.method === 'GET' && pathname === '/api/system/doctor') {
      if (parsed.searchParams.get('live') === 'true') {
        stats.liveDoctorCalls += 1;
      }
      sendJson(res, 200, {
        overall_status: 'warn',
        checked_at_ms: 1700000000000,
        summary: { ok: 5, warn: 1, fail: 0 },
        seeding: [
          {
            acquisition_id: 'acq_bt_1',
            uploaded_bytes: 1048576,
            total_bytes: 2097152,
            ratio: 0.5,
            elapsed_secs: 120,
            ratio_goal: 1.0,
            time_goal_minutes: 60,
          },
        ],
        checks: [
          {
            id: 'sqlite-wal-fs',
            section: 'Database',
            title: 'SQLite WAL Storage Filesystem',
            status: 'ok',
            message: 'AppData sits on ext4.',
            fix: null,
            detail: null,
          },
          {
            id: 'hardlink-topology',
            section: 'Mount Topology',
            title: 'Instant Hardlink Volume Topology',
            status: 'warn',
            message: 'Cross-device mounts detected.',
            fix: 'Mount shared /data parent.',
            detail: null,
          },
        ],
      });
      return;
    }
    if (req.method === 'GET' && pathname === '/api/system/storage') {
      sendJson(res, 200, [
        {
          key: 'download_root',
          label: 'Downloads',
          path: '/data/downloads',
          resolved_path: '/data/downloads',
          configured: true,
          exists: true,
          total_bytes: 100_000_000_000,
          free_bytes: 50_000_000_000,
          available_bytes: 50_000_000_000,
        },
      ]);
      return;
    }
    if (req.method === 'GET' && pathname === '/api/system/logs') {
      sendJson(res, 200, [
        {
          timestamp_ms: 1000,
          level: 'WARN',
          target: 'flasharr_providers::fshare',
          message:
            `Retrying VIP login (token=${apiKey}, app_key=fshare_app_9988, passkey=tracker_pk_7766, Bearer secret_jwt_abc)`,
        },
        {
          timestamp_ms: 2000,
          level: 'ERROR',
          target: 'flasharr_engine::runner',
          message: 'Segment 3 reset by peer',
        },
      ]);
      return;
    }

    // Embedded *arr & discovery (per-library radarr vs sonarr)
    if (req.method === 'GET' && pathname === '/api/arr/status') {
      sendJson(res, 200, { items: [{ library: 'radarr', version: 'embedded-3.0' }] });
      return;
    }
    if (req.method === 'GET' && pathname === '/api/arr/health') {
      sendJson(res, 200, { items: [] });
      return;
    }
    if (req.method === 'GET' && pathname === '/api/arr/queue') {
      sendJson(res, 200, { items: [] });
      return;
    }
    if (req.method === 'GET' && pathname === '/api/arr/tasks') {
      sendJson(res, 200, { items: [{ name: 'rss_sync', interval: '15 minutes', last_execution: 100 }] });
      return;
    }
    if (req.method === 'POST' && pathname === '/api/arr/tasks/run') {
      let raw = '';
      req.on('data', (c) => {
        raw += c;
      });
      req.on('end', () => {
        const body = JSON.parse(raw || '{}');
        stats.tasksRun.push(body.task_name);
        sendJson(res, 200, { id: `embedded:${body.task_name}`, status: 'queued' });
      });
      return;
    }
    if (req.method === 'GET' && pathname === '/api/arr/disk-space') {
      sendJson(res, 200, { items: [{ path: '/data', free_space: 50_000_000_000, total_space: 100_000_000_000 }] });
      return;
    }
    if (req.method === 'GET' && pathname === '/api/arr/config/root-folders') {
      const lib = parsed.searchParams.get('library') || 'radarr';
      if (lib === 'sonarr') {
        sendJson(res, 200, [{ id: 2, path: '/data/media/tv', free_space: 50_000_000_000 }]);
      } else {
        sendJson(res, 200, [{ id: 1, path: '/data/media/movies', free_space: 50_000_000_000 }]);
      }
      return;
    }
    if (req.method === 'GET' && pathname === '/api/arr/config/quality-profiles') {
      const lib = parsed.searchParams.get('library') || 'radarr';
      if (lib === 'sonarr') {
        sendJson(res, 200, [{ id: 4, name: 'TV 1080p WEB', items: [] }]);
      } else {
        sendJson(res, 200, [{ id: 1, name: 'Vietnamese VIP Preferred', items: [] }]);
      }
      return;
    }
    if (req.method === 'GET' && pathname === '/api/arr/config/quality-profiles/1/rules') {
      sendJson(res, 200, { id: 1, name: 'Vietnamese VIP Preferred', viet_dub: 200, viet_sub: 120 });
      return;
    }
    if (req.method === 'GET' && pathname === '/api/arr/config/trash-guides/presets') {
      sendJson(res, 200, [{ id: 'uhd-bluray-web', name: 'UHD Bluray + WEB', rule_count: 6 }]);
      return;
    }
    if (req.method === 'GET' && pathname === '/api/arr/lists') {
      sendJson(res, 200, []);
      return;
    }
    if (req.method === 'GET' && pathname === '/api/library/movies') {
      sendJson(res, 200, {
        total: 2,
        items: [
          { id: 1, title: 'Inception', year: 2010 },
          { id: 2, title: 'Dune: Part Two', year: 2024 },
        ],
      });
      return;
    }
    if (req.method === 'GET' && pathname === '/api/discovery/tv/resolve/95396') {
      sendJson(res, 200, {
        canonical_tvdb_id: 371980,
        legacy_tmdb_id: 95396,
        is_canonical_tv_route: false,
      });
      return;
    }
    if (req.method === 'GET' && pathname === '/api/discovery/collections/incomplete') {
      sendJson(res, 200, [{ tmdb_collection_id: 10, name: 'Dune Collection', owned_count: 1, total_parts: 2 }]);
      return;
    }

    // Search + Verdicts
    if (req.method === 'POST' && pathname === '/api/searches') {
      sendJson(res, 201, {
        id: 'srch_mock_01',
        topic: 'search:srch_mock_01',
      });
      return;
    }
    if (req.method === 'GET' && pathname === '/api/searches/srch_mock_01') {
      const watched = (stats.activeSearchWatchers.get('search:srch_mock_01') || 0) > 0;
      sendJson(res, 200, {
        id: 'srch_mock_01',
        state: watched ? 'finished' : 'cancelled',
        sources: [{ source: 'fshare-catalog', state: 'done', count: 2, message: null }],
        rows: [
          {
            id: 'cand_1',
            name: 'Inception.2010.2160p.WEB-DL.DV.HEVC.VietSub.mkv',
            quality: 2160,
            size_bytes: 18_000_000_000,
            seeders: null,
            cache: { kind: 'unknown' },
            candidates: ['cand_1'],
            sources: ['fshare-catalog'],
          },
          {
            id: 'cand_2',
            name: 'Inception.2010.CAM.XviD.avi',
            quality: 480,
            size_bytes: 700_000_000,
            seeders: 2,
            cache: { kind: 'unknown' },
            candidates: ['cand_2'],
            sources: ['yts'],
          },
        ],
      });
      return;
    }
    if (req.method === 'GET' && pathname === '/api/searches/srch_mock_01/verdicts') {
      if ((stats.activeSearchWatchers.get('search:srch_mock_01') || 0) === 0) {
        sendJson(res, 404, { error: { code: 'not_found', message: 'That search session has ended.' } });
        return;
      }
      sendJson(res, 200, [
        {
          row_id: 'cand_1',
          verdict: {
            accepted: true,
            total_score: 420,
            quality_rung: 'WEBDL-2160p',
            source_tier: 'fshare_vip',
            matched_traits: [
              { name: 'VietSub', score: 120 },
              { name: 'Dolby Vision', score: 150 },
            ],
            rejection_reasons: [],
          },
        },
        {
          row_id: 'cand_2',
          verdict: {
            accepted: false,
            total_score: -1000,
            quality_rung: 'CAM',
            source_tier: 'public_torrent',
            matched_traits: [],
            rejection_reasons: ['Quality CAM is disallowed by profile'],
          },
        },
      ]);
      return;
    }
    if (req.method === 'DELETE' && pathname === '/api/searches/srch_mock_01') {
      stats.deletedSearches.push('srch_mock_01');
      res.writeHead(204);
      res.end();
      return;
    }

    // Acquisitions & Real PluginDto shape (`{ plugin, name, ports, fields }`)
    if (req.method === 'GET' && pathname === '/api/acquisitions') {
      const staleUpdatedAt = Date.now() - 300_000;
      sendJson(res, 200, {
        items: [
          { id: 'acq_bt_1', title: 'Inception 2160p', state: 'completed' },
          {
            id: 'acq_stalled_1',
            title: 'Doraemon.2006.mkv',
            state: 'downloading',
            provider_label: 'Fshare',
            transport: 'http',
            updated_at: staleUpdatedAt,
            progress: {
              done_bytes: 500_000,
              total_bytes: 2_000_000,
              bytes_per_sec: 0,
              percent: 25,
            },
          },
          {
            id: 'acq_429_1',
            title: 'Bluey.S02E20.mkv',
            state: 'failed',
            provider_label: 'Direct HTTP',
            transport: 'http',
            updated_at: staleUpdatedAt,
            error: {
              class: 'rate_limited',
              message: 'Direct HTTP: link probe answered HTTP 429',
            },
          },
        ],
        next_cursor: null,
      });
      return;
    }
    if (req.method === 'POST' && pathname === '/api/acquisitions/batch') {
      let raw = '';
      req.on('data', (c) => {
        raw += c;
      });
      req.on('end', () => {
        const body = JSON.parse(raw || '{}');
        stats.batchRetries.push(body);
        sendJson(res, 200, {
          results: (body.ids || []).map((id) => ({ id, ok: true })),
        });
      });
      return;
    }
    if (req.method === 'POST' && pathname === '/api/acquisitions/acq_bt_1/files/retry-import') {
      let raw = '';
      req.on('data', (c) => {
        raw += c;
      });
      req.on('end', () => {
        const body = JSON.parse(raw || '{}');
        stats.fileImportRetries.push(body.name);
        sendJson(res, 200, { id: 'acq_bt_1', state: 'importing' });
      });
      return;
    }
    if (req.method === 'GET' && pathname.startsWith('/api/settings/')) {
      const section = pathname.slice('/api/settings/'.length);
      if (section === 'downloads') {
        sendJson(res, 200, { max_concurrent: 3, download_root: '/data/downloads' });
      } else {
        sendJson(res, 200, { section, ok: true });
      }
      return;
    }
    if (req.method === 'GET' && pathname === '/api/catalog/sync-status') {
      sendJson(res, 200, { running: false, indexed_items: 1200, last_error: null });
      return;
    }
    if (req.method === 'GET' && pathname === '/api/catalog/sources') {
      sendJson(res, 200, [{ id: 'src_1', label: 'VN Movies' }]);
      return;
    }
    if (req.method === 'GET' && pathname.startsWith('/api/subtitles/file/')) {
      sendJson(res, 200, [{ language: 'vi', format: 'srt', external: true }]);
      return;
    }
    if (req.method === 'GET' && pathname === '/api/dubbing/settings') {
      sendJson(res, 200, { enabled: true, url: 'http://192.168.1.200:8000', api_key_set: true });
      return;
    }
    if (req.method === 'GET' && pathname === '/api/dubbing/health') {
      sendJson(res, 200, { status: 'ok', version: '2.2', credits: { vibi: 100 } });
      return;
    }
    if (req.method === 'GET' && pathname === '/api/dubbing/batches') {
      sendJson(res, 200, { items: [{ id: 'batch_1', status: 'review_required' }] });
      return;
    }
    if (req.method === 'GET' && pathname === '/api/dubbing/batches/batch_1') {
      sendJson(res, 200, { id: 'batch_1', status: 'review_required', jobs: [{ id: 'job_1' }] });
      return;
    }
    if (req.method === 'GET' && pathname === '/api/dubbing/jobs/job_1/cues') {
      sendJson(res, 200, { cues: [{ id: 1, text: 'Xin chào' }, { id: 2, text: 'Tạm biệt' }] });
      return;
    }
    if (req.method === 'GET' && pathname === '/api/dubbing/jobs/job_1/review-items') {
      sendJson(res, 200, [
        { id: 'r1', reason: 'cps', speaker_id: 'UNKNOWN' },
        { id: 'r2', reason: 'overlap' },
      ]);
      return;
    }
    if (req.method === 'GET' && pathname === '/api/dubbing/voices') {
      sendJson(res, 200, { items: [{ id: 'v1', name: 'Minh', provider: 'vibi' }] });
      return;
    }
    if (req.method === 'GET' && pathname.startsWith('/api/dubbing/rosters/')) {
      sendJson(res, 200, { entries: [] });
      return;
    }
    if (req.method === 'GET' && pathname.startsWith('/api/dubbing/voice-mappings/')) {
      sendJson(res, 200, { mappings: [] });
      return;
    }
    if (req.method === 'GET' && pathname.startsWith('/api/dubbing/glossaries/')) {
      sendJson(res, 200, { terms: [] });
      return;
    }
    if (req.method === 'GET' && pathname.startsWith('/api/dubbing/casting-profiles/')) {
      sendJson(res, 200, { profile: {} });
      return;
    }
    if (req.method === 'POST' && pathname === '/api/acquisitions/acq_bt_1/pause') {
      stats.pausedAcquisitions.push('acq_bt_1');
      sendJson(res, 200, { id: 'acq_bt_1', state: 'paused' });
      return;
    }
    if (req.method === 'GET' && pathname === '/api/plugins') {
      sendJson(res, 200, [
        {
          plugin: 'fshare',
          name: 'Fshare VIP',
          ports: ['search_source', 'download_provider'],
          fields: [{ name: 'password', label: 'Password', kind: 'text', required: true, secret: true, help: null }],
        },
        {
          plugin: 'tmdb',
          name: 'TMDB',
          ports: ['metadata_provider'],
          fields: [{ name: 'api_key', label: 'API Key', kind: 'text', required: true, secret: true, help: null }],
        },
      ]);
      return;
    }
    if (req.method === 'GET' && pathname === '/api/plugin-instances') {
      sendJson(res, 200, [
        {
          id: 'inst_fs_1',
          plugin: 'fshare',
          name: 'My Fshare VIP',
          enabled: true,
          settings: {},
          secrets: [{ name: 'password', set: true }],
          created_at: 1700000000000,
          updated_at: 1700000000000,
        },
      ]);
      return;
    }
    if (req.method === 'GET' && pathname === '/api/providers/status') {
      sendJson(res, 200, [
        {
          instance_id: 'inst_fs_1',
          plugin: 'fshare',
          name: 'My Fshare VIP',
          enabled: true,
          last_check: { healthy: true, message: 'VIP active', latency_ms: 12 },
          checked_at: 1700000000000,
        },
      ]);
      return;
    }

    sendJson(res, 404, { error: { code: 'not_found', message: `Unhandled mock path ${pathname}` } });
  };

  const server = tls
    ? https.createServer({ key: tls.key, cert: tls.cert }, requestHandler)
    : http.createServer(requestHandler);

  // RFC 6455 `/api/ws` upgrade handler
  server.on('upgrade', (req, socket) => {
    const cookieHeader = String(req.headers.cookie || '');
    const authed =
      req.headers['x-api-key'] === apiKey ||
      cookieHeader.includes(`flasharr_session=${sessionToken}`);
    if (!authed) {
      const body = JSON.stringify({
        error: { code: 'session_required', message: 'WebSocket requires session.' },
      });
      socket.write(
        `HTTP/1.1 401 Unauthorized\r\nContent-Type: application/json\r\nContent-Length: ${Buffer.byteLength(body)}\r\nConnection: close\r\n\r\n${body}`,
      );
      socket.destroy();
      return;
    }

    stats.wsConnections += 1;
    const key = req.headers['sec-websocket-key'];
    const accept = crypto
      .createHash('sha1')
      .update(key + WS_GUID)
      .digest('base64');

    // Coalesce an immediate application `{"type":"ping"}` frame right after 101 headers to test `head` handling!
    const pingFrame = encodeServerWsFrame(0x1, JSON.stringify({ type: 'ping' }));
    const headersBuf = Buffer.from(
      `HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: ${accept}\r\n\r\n`,
      'ascii',
    );
    socket.write(Buffer.concat([headersBuf, pingFrame]));

    const watchedTopics = new Set();
    let rx = Buffer.alloc(0);

    const cleanupWatchers = () => {
      for (const topic of watchedTopics) {
        const prev = stats.activeSearchWatchers.get(topic) || 0;
        if (prev <= 1) stats.activeSearchWatchers.delete(topic);
        else stats.activeSearchWatchers.set(topic, prev - 1);
      }
      watchedTopics.clear();
    };

    socket.on('data', (chunk) => {
      rx = Buffer.concat([rx, chunk]);
      while (rx.length >= 2) {
        const decoded = tryDecodeWsFrame(rx);
        if (!decoded) break;
        rx = rx.subarray(decoded.totalBytes);
        if (decoded.opcode === 0x8) {
          cleanupWatchers();
          socket.end();
          return;
        }
        if (decoded.opcode === 0xa) {
          stats.wsControlPongs += 1;
          continue;
        }
        if (decoded.opcode === 0x1) {
          const msg = JSON.parse(decoded.payload.toString('utf8'));
          if (msg.type === 'pong') {
            stats.wsPongs += 1;
          } else if (msg.type === 'subscribe') {
            stats.wsSubscribes.push(msg);
            watchedTopics.add(msg.topic);
            stats.activeSearchWatchers.set(
              msg.topic,
              (stats.activeSearchWatchers.get(msg.topic) || 0) + 1,
            );
            socket.write(
              encodeServerWsFrame(
                0x1,
                JSON.stringify({ type: 'subscribed', topic: msg.topic, latest: 2 }),
              ),
            );
            if (msg.topic === 'acquisition' && msg.after !== undefined) {
              // Send fragmented text frame with an interleaved RFC 6455 0x9 control ping mid-fragment!
              const eventJson = JSON.stringify({
                type: 'events',
                topic: 'acquisition',
                latest: 2,
                items: [
                  {
                    seq: 2,
                    event: {
                      kind: 'acquisition_changed',
                      id: 'acq_bt_1',
                      state: 'downloading',
                    },
                  },
                ],
              });
              const half = Math.floor(eventJson.length / 2);
              socket.write(encodeServerWsFrame(0x1, eventJson.slice(0, half), false));
              socket.write(encodeServerWsFrame(0x9, Buffer.from('hb')));
              socket.write(encodeServerWsFrame(0x0, eventJson.slice(half), true));
            } else if (msg.topic === 'system') {
              // Send a >64 KiB (`len7 === 127` 64-bit length header) single frame!
              const bigNote = 'V'.repeat(72_000);
              const bigEventJson = JSON.stringify({
                type: 'events',
                topic: 'system',
                latest: 9,
                items: [
                  {
                    seq: 9,
                    event: {
                      kind: 'system_notice',
                      payload: bigNote,
                    },
                  },
                ],
              });
              socket.write(encodeServerWsFrame(0x1, bigEventJson, true));
            } else if (msg.topic === 'search:truncate_test') {
              // Write only the first 4 KiB of a 70 KiB (`len7 === 127`) frame, then abruptly FIN-close TCP!
              const hugeBuf = Buffer.alloc(70_000, 0x41);
              const fullFrame = encodeServerWsFrame(0x1, hugeBuf, true);
              socket.write(fullFrame.subarray(0, 4096));
              socket.end();
              return;
            } else if (msg.topic.startsWith('search:')) {
              const sid = msg.topic.slice('search:'.length);
              socket.write(
                encodeServerWsFrame(
                  0x1,
                  JSON.stringify({
                    type: 'events',
                    topic: msg.topic,
                    latest: 3,
                    items: [
                      { seq: 3, event: { kind: 'search_done', search: sid, total: 2 } },
                    ],
                  }),
                ),
              );
            }
          }
        }
      }
    });

    socket.on('close', cleanupWatchers);
    socket.on('error', cleanupWatchers);
  });

  await new Promise((resolve) => server.listen(0, '127.0.0.1', resolve));
  const port = server.address().port;
  const scheme = tls ? 'https' : 'http';
  return {
    baseUrl: `${scheme}://127.0.0.1:${port}`,
    host: `127.0.0.1:${port}`,
    port,
    apiKey,
    sessionToken,
    stats,
    close: () => new Promise((resolve) => server.close(() => resolve())),
  };
}

// ============================================================================
// 1. Protocol, Framing, EPIPE & Edge-Case Unit Tests
// ============================================================================

test('Stdio parser handles 1-byte chunked multi-byte UTF-8 in newline, Content-Length, and Content-Type-first modes', () => {
  const received = [];
  const errors = [];
  const parser = createStdioFrameParser({
    onFrame: (msg, mode) => received.push({ msg, mode }),
    onParseError: (err, mode) => errors.push({ err, mode }),
  });

  const msg1 = { jsonrpc: '2.0', id: 0, method: 'ping', note: 'Phụ đề tiếng Việt — Severance 🎬' };
  const msg2 = { jsonrpc: '2.0', id: 'req-2', method: 'tools/list', note: 'Đường dẫn cứng' };
  const msg3 = { jsonrpc: '2.0', id: 3, method: 'resources/list', note: 'Content-Type header first' };
  const msg3Json = JSON.stringify(msg3);
  const msg3Wire =
    `Content-Type: application/vscode-jsonrpc; charset=utf-8\r\n` +
    `Content-Length: ${Buffer.byteLength(msg3Json, 'utf8')}\r\n\r\n${msg3Json}`;

  const wire = Buffer.concat([
    Buffer.from(encodeStdioFrame(msg1, 'newline'), 'utf8'),
    Buffer.from(encodeStdioFrame(msg2, 'content-length'), 'utf8'),
    Buffer.from(msg3Wire, 'utf8'),
  ]);

  // Feed 1 byte at a time to split multi-byte UTF-8 codepoints and CRLF headers across chunks.
  for (let i = 0; i < wire.length; i += 1) {
    parser.push(wire.subarray(i, i + 1));
  }

  assert.equal(errors.length, 0);
  assert.equal(received.length, 3);
  assert.equal(received[0].mode, 'newline');
  assert.deepEqual(received[0].msg, msg1);
  assert.equal(received[1].mode, 'content-length');
  assert.deepEqual(received[1].msg, msg2);
  assert.equal(received[2].mode, 'content-length');
  assert.deepEqual(received[2].msg, msg3);
});

test('JSON-RPC dispatcher validates ids, params, logging levels, -32002 missing resources, and EPIPE stream errors', async () => {
  const srv = createFlasharrMcpServer({ env: {} });

  // Notification -> null response
  const notifRes = await srv.handleParsedPayload({
    jsonrpc: '2.0',
    method: 'notifications/initialized',
  });
  assert.equal(notifRes, null);

  // id: 0 and id: "" must NOT be treated as notifications!
  const zeroIdRes = await srv.handleParsedPayload({ jsonrpc: '2.0', id: 0, method: 'ping' });
  assert.equal(zeroIdRes.id, 0);
  assert.deepEqual(zeroIdRes.result, {});

  const emptyStrIdRes = await srv.handleParsedPayload({ jsonrpc: '2.0', id: '', method: 'ping' });
  assert.equal(emptyStrIdRes.id, '');

  // Non-scalar id ({} / [] / boolean) -> -32600 with id: null
  for (const badId of [{ nested: 1 }, [1], true]) {
    const badIdRes = await srv.handleParsedPayload({ jsonrpc: '2.0', id: badId, method: 'ping' });
    assert.equal(badIdRes.id, null);
    assert.equal(badIdRes.error.code, -32600);
  }

  // Primitive params -> -32602
  const primParams = await srv.handleParsedPayload({
    jsonrpc: '2.0',
    id: 9,
    method: 'tools/list',
    params: 'not-an-object',
  });
  assert.equal(primParams.error.code, -32602);

  // Version negotiation: known version echoed, unknown falls back to 2025-03-26
  const init2024 = await srv.handleParsedPayload({
    jsonrpc: '2.0',
    id: 1,
    method: 'initialize',
    params: { protocolVersion: '2024-11-05' },
  });
  assert.equal(init2024.result.protocolVersion, '2024-11-05');

  const initFuture = await srv.handleParsedPayload({
    jsonrpc: '2.0',
    id: 2,
    method: 'initialize',
    params: { protocolVersion: '2099-01-01' },
  });
  assert.equal(initFuture.result.protocolVersion, '2025-03-26');

  // logging/setLevel validation
  const okLog = await srv.handleParsedPayload({
    jsonrpc: '2.0',
    id: 6,
    method: 'logging/setLevel',
    params: { level: 'warning' },
  });
  assert.deepEqual(okLog.result, {});
  assert.equal(srv.getLogLevel(), 'warning');

  const badLog = await srv.handleParsedPayload({
    jsonrpc: '2.0',
    id: 7,
    method: 'logging/setLevel',
    params: { level: 'not-a-syslog-level' },
  });
  assert.equal(badLog.error.code, -32602);

  // Missing resource -> MCP standard -32002
  const missingRes = await srv.handleParsedPayload({
    jsonrpc: '2.0',
    id: 8,
    method: 'resources/read',
    params: { uri: 'flasharr://nonexistent/resource' },
  });
  assert.equal(missingRes.error.code, -32002);
  assert.equal(missingRes.error.data.uri, 'flasharr://nonexistent/resource');

  // Empty batch -> -32600
  const emptyBatch = await srv.handleParsedPayload([]);
  assert.equal(emptyBatch.error.code, -32600);

  // Mixed batch (1 notification + 1 request -> array of 1 response)
  const batchRes = await srv.handleParsedPayload([
    { jsonrpc: '2.0', method: 'notifications/initialized' },
    { jsonrpc: '2.0', id: 42, method: 'ping' },
  ]);
  assert.ok(Array.isArray(batchRes));
  assert.equal(batchRes.length, 1);
  assert.equal(batchRes[0].id, 42);

  // Unknown method -> -32601; unknown tool & non-object arguments -> -32602
  const unknownMethod = await srv.handleParsedPayload({
    jsonrpc: '2.0',
    id: 3,
    method: 'nonexistent/method',
  });
  assert.equal(unknownMethod.error.code, -32601);

  const unknownTool = await srv.handleParsedPayload({
    jsonrpc: '2.0',
    id: 4,
    method: 'tools/call',
    params: { name: 'flasharr_nonexistent', arguments: {} },
  });
  assert.equal(unknownTool.error.code, -32602);

  const badArgs = await srv.handleParsedPayload({
    jsonrpc: '2.0',
    id: 5,
    method: 'tools/call',
    params: { name: 'flasharr_doctor', arguments: ['not-an-object'] },
  });
  assert.equal(badArgs.error.code, -32602);

  // Broken stdout pipe (EPIPE) must never throw an uncaught error
  const inStream = new PassThrough();
  const outStream = new PassThrough();
  startStdioServer({ inputStream: inStream, outputStream: outStream, env: {} });
  const epipeErr = Object.assign(new Error('write EPIPE'), { code: 'EPIPE' });
  assert.doesNotThrow(() => {
    outStream.emit('error', epipeErr);
    inStream.write(`${JSON.stringify({ jsonrpc: '2.0', id: 99, method: 'ping' })}\n`);
    inStream.end();
  });
});

test('URL validation, protected-host canonicalization (IPv6-mapped, trailing dot, default ports), redirects, and secret scrubbing', async () => {
  assert.equal(normalizeBaseUrl('http://192.168.1.112:8686///'), 'http://192.168.1.112:8686');
  assert.throws(() => normalizeBaseUrl('file:///etc/passwd'), /Unsupported protocol/);
  assert.throws(() => normalizeBaseUrl('http://admin:secret@127.0.0.1:8484'), /Credentials embedded/);
  assert.throws(() => normalizeBaseUrl('http://127.0.0.1:8484?apikey=leak'), /Query parameters/);

  // Canonicalization unmaps IPv4-mapped IPv6 and trailing dots
  assert.equal(canonicalizeHostname('[::ffff:192.168.1.112]'), '192.168.1.112');
  assert.equal(canonicalizeHostname('[::ffff:c0a8:0170]'), '192.168.1.112');
  assert.equal(canonicalizeHostname('Flasharr.LAN...'), 'flasharr.lan');

  const rules = [
    parseProtectedHostRule('192.168.1.112:8484'),
    parseProtectedHostRule('prod-box.lan'),
    parseProtectedHostRule('web-only.lan:80'),
  ];
  assert.equal(isProtectedEndpoint('http://192.168.1.112:8484', rules), true);
  assert.equal(isProtectedEndpoint('http://[::ffff:192.168.1.112]:8484', rules), true);
  assert.equal(isProtectedEndpoint('http://192.168.1.112.:8484', rules), true);
  assert.equal(isProtectedEndpoint('http://192.168.1.112:8686', rules), false);
  assert.equal(isProtectedEndpoint('https://prod-box.lan:9443', rules), true);
  assert.equal(isProtectedEndpoint('http://web-only.lan', rules), true);
  assert.equal(isProtectedEndpoint('https://web-only.lan', rules), false);

  // Cross-origin redirect must NOT forward X-Api-Key or follow cross-origin target!
  let leakedHeader = null;
  const targetSrv = http.createServer((req, res) => {
    leakedHeader = req.headers['x-api-key'] || null;
    res.writeHead(200, { 'Content-Type': 'application/json' });
    res.end('{"ok":true}');
  });
  await new Promise((r) => targetSrv.listen(0, '127.0.0.1', r));
  const targetPort = targetSrv.address().port;

  const redirectSrv = http.createServer((_req, res) => {
    res.writeHead(307, { Location: `http://127.0.0.1:${targetPort}/api/health` });
    res.end();
  });
  await new Promise((r) => redirectSrv.listen(0, '127.0.0.1', r));
  const redirectPort = redirectSrv.address().port;

  try {
    const client = createFlasharrClient({
      FLASHARR_MCP_URL: `http://127.0.0.1:${redirectPort}`,
      FLASHARR_MCP_API_KEY: 'super-sensitive-flasharr-key',
    });
    await assert.rejects(
      () => client.request('GET', '/api/system/doctor'),
      /Blocked unsafe HTTP 307 redirect/,
    );
    assert.equal(leakedHeader, null, 'Cross-origin redirect must never receive X-Api-Key');
  } finally {
    await new Promise((r) => redirectSrv.close(r));
    await new Promise((r) => targetSrv.close(r));
  }

  // Secret scrubbing covers known secrets, Bearer, session cookies, passkey/app_key/x-api-key, and Discord/Slack webhooks
  const scrubbed = scrubSecrets(
    'Failed key=my-super-secret-key, Bearer eyJhbGciOiJIUzI1NiJ9, Cookie flasharr_session=sess_12345, ' +
      'https://vip:pw123@fshare.vn/file?apikey=abc987&passkey=tor_pk_55, app_key=fshare_ak_44, X-Api-Key: hdr_key_99, ' +
      'https://discord.com/api/webhooks/123456789/discord_secret_tok_xyz, ' +
      'https://hooks.slack.com/services/T111/B222/slackSecret333',
    ['my-super-secret-key'],
  );
  for (const forbidden of [
    'my-super-secret-key',
    'eyJhbGciOiJIUzI1NiJ9',
    'sess_12345',
    'vip:pw123',
    'abc987',
    'tor_pk_55',
    'fshare_ak_44',
    'hdr_key_99',
    'discord_secret_tok_xyz',
    'slackSecret333',
  ]) {
    assert.ok(!scrubbed.includes(forbidden), `Expected "${forbidden}" to be redacted in: ${scrubbed}`);
  }
  // Ensure legitimate boolean/metadata JSON fields are NOT mangled
  const safeJson = JSON.stringify({
    has_api_key: true,
    secrets: [{ name: 'password', set: true }],
  });
  assert.equal(scrubSecrets(safeJson), safeJson);
});

// ============================================================================
// 2. Real Child-Process Stdio Subprocess Verification
// ============================================================================

test('Spawned flasharr-mcp.mjs subprocess speaks pure JSON-RPC over stdio and exits cleanly', async () => {
  const child = spawn(process.execPath, [MCP_SCRIPT], {
    stdio: ['pipe', 'pipe', 'pipe'],
    env: {
      ...process.env,
      FLASHARR_MCP_URL: 'http://127.0.0.1:8484',
      FLASHARR_MCP_ALLOW_ACTIONS: 'false',
    },
  });

  const stdoutChunks = [];
  const stderrChunks = [];
  child.stdout.on('data', (c) => stdoutChunks.push(c));
  child.stderr.on('data', (c) => stderrChunks.push(c));

  const requests = [
    { jsonrpc: '2.0', id: 1, method: 'initialize', params: { protocolVersion: '2025-03-26' } },
    { jsonrpc: '2.0', method: 'notifications/initialized' },
    { jsonrpc: '2.0', id: 2, method: 'tools/list' },
    { jsonrpc: '2.0', id: 3, method: 'resources/list' },
    { jsonrpc: '2.0', id: 4, method: 'prompts/list' },
  ];
  for (const req of requests) {
    child.stdin.write(`${JSON.stringify(req)}\n`);
  }
  child.stdin.end();

  const exitCode = await new Promise((resolve, reject) => {
    const timer = setTimeout(() => {
      child.kill('SIGKILL');
      reject(new Error('Subprocess timed out waiting to exit after stdin EOF'));
    }, 8000);
    child.on('exit', (code) => {
      clearTimeout(timer);
      resolve(code);
    });
  });

  assert.equal(exitCode, 0, `Stderr: ${Buffer.concat(stderrChunks).toString('utf8')}`);
  const lines = Buffer.concat(stdoutChunks)
    .toString('utf8')
    .trim()
    .split('\n')
    .filter(Boolean);
  assert.equal(lines.length, 4, 'Must emit exact 4 JSON-RPC responses (0 for notification)');
  const parsed = lines.map((line) => JSON.parse(line));
  assert.equal(parsed[0].id, 1);
  assert.equal(parsed[1].id, 2);
  assert.equal(parsed[1].result.tools.length, 15);
  assert.equal(parsed[2].id, 3);
  assert.equal(parsed[2].result.resources.length, 5);
  assert.equal(parsed[3].id, 4);
  assert.equal(parsed[3].result.prompts.length, 4);
});

// ============================================================================
// 3. Live Tools, Multi-Library Fan-Out, PluginDto.ports & Safety Gate Tests
// ============================================================================

test('All live diagnostic tools, multi-library fan-out, WebSocket >64KiB/truncation, lazy login, and safety gates work', async () => {
  const mock = await startMockFlasharrV3();
  try {
    // A) Unauthenticated client: doctor degrades gracefully; logs & ws return 401 with hint
    const unauthSrv = createFlasharrMcpServer({
      env: { FLASHARR_MCP_URL: mock.baseUrl },
    });
    const unauthDocRes = await unauthSrv.handleParsedPayload({
      jsonrpc: '2.0',
      id: 1,
      method: 'tools/call',
      params: { name: 'flasharr_doctor', arguments: {} },
    });
    assert.ok(!unauthDocRes.result.isError);
    const unauthDoc = JSON.parse(unauthDocRes.result.content[0].text);
    assert.equal(unauthDoc.health.version, '3.0.0');
    assert.equal(unauthDoc.authenticated_diagnostics, null);
    assert.match(unauthDoc.auth_note, /FLASHARR_MCP_API_KEY/);

    const unauthWsRes = await unauthSrv.handleParsedPayload({
      jsonrpc: '2.0',
      id: 2,
      method: 'tools/call',
      params: { name: 'flasharr_ws_replay', arguments: { topics: ['acquisition'], duration_ms: 300 } },
    });
    assert.equal(unauthWsRes.result.isError, true);
    assert.match(unauthWsRes.result.content[0].text, /401.*FLASHARR_MCP_API_KEY/);

    // A2) Lazy-login client extracts flasharr_session from multi-Set-Cookie response and scrubs token
    const lazyClient = createFlasharrClient({
      FLASHARR_MCP_URL: mock.baseUrl,
      FLASHARR_MCP_USERNAME: 'admin',
      FLASHARR_MCP_PASSWORD: 'test-password',
    });
    const lazyDoc = await lazyClient.request('GET', '/api/system/doctor');
    assert.equal(lazyDoc.ok, true);
    assert.equal(lazyClient.scrub(`leaked=${mock.sessionToken}`), 'leaked=[REDACTED]');

    // B) Authenticated read-only client
    const authedSrv = createFlasharrMcpServer({
      env: {
        FLASHARR_MCP_URL: mock.baseUrl,
        FLASHARR_MCP_API_KEY: mock.apiKey,
        FLASHARR_MCP_ALLOW_ACTIONS: 'false',
      },
    });

    const callTool = async (name, args = {}) => {
      const rpc = await authedSrv.handleParsedPayload({
        jsonrpc: '2.0',
        id: 10,
        method: 'tools/call',
        params: { name, arguments: args },
      });
      assert.ok(rpc.result, `Expected result for ${name}, got ${JSON.stringify(rpc)}`);
      return {
        isError: Boolean(rpc.result.isError),
        data: JSON.parse(rpc.result.content[0].text),
        rawText: rpc.result.content[0].text,
      };
    };

    // 1. flasharr_doctor (only_issues: true)
    const doc = await callTool('flasharr_doctor', { only_issues: true });
    assert.equal(doc.isError, false);
    assert.equal(doc.data.authenticated_diagnostics.overall_status, 'warn');
    assert.equal(doc.data.authenticated_diagnostics.checks.length, 1);
    assert.equal(doc.data.authenticated_diagnostics.checks[0].id, 'hardlink-topology');
    assert.equal(doc.data.storage[0].key, 'download_root');

    // 2. flasharr_logs_query (verifies target_prefix filter AND scrubbing of API key, app_key, passkey, Bearer!)
    const logs = await callTool('flasharr_logs_query', {
      level: 'WARN',
      target_prefix: 'flasharr_providers',
    });
    assert.equal(logs.isError, false);
    assert.equal(logs.data.returned, 1);
    assert.ok(!logs.rawText.includes(mock.apiKey), 'Configured API key must be scrubbed from logs');
    assert.ok(!logs.rawText.includes('fshare_app_9988'), 'app_key must be scrubbed from logs');
    assert.ok(!logs.rawText.includes('tracker_pk_7766'), 'passkey must be scrubbed from logs');
    assert.ok(!logs.rawText.includes('secret_jwt_abc'), 'Bearer token must be scrubbed from logs');

    // 3. flasharr_ws_replay (coalesced ping + interleaved 0x9 control ping mid-fragment + >64KiB len7===127 + live_only + mid-frame truncation)
    const badTopic = await callTool('flasharr_ws_replay', { topics: ['legacy_bad_topic'] });
    assert.equal(badTopic.isError, true);

    const wsReplay = await callTool('flasharr_ws_replay', {
      topics: ['acquisition', 'acquisition'], // duplicate topic must be deduplicated
      after: 0,
      duration_ms: 2000,
      max_events: 1,
    });
    assert.equal(wsReplay.isError, false);
    assert.equal(wsReplay.data.subscribed.length, 1, 'Duplicate topic must be subscribed once');
    assert.equal(wsReplay.data.stoppedReason, 'max_events_reached');
    assert.equal(
      wsReplay.data.pingsAnswered,
      2,
      'Both coalesced JSON ping and mid-fragment RFC 6455 0x9 control ping must be answered',
    );
    for (let i = 0; i < 20 && mock.stats.wsControlPongs < 1; i += 1) {
      await new Promise((r) => setTimeout(r, 10));
    }
    assert.equal(mock.stats.wsControlPongs, 1);
    assert.equal(wsReplay.data.events[0].items[0].event.id, 'acq_bt_1');

    // 3b. >64 KiB (`len7 === 127` 64-bit length header) single frame
    const wsBig = await callTool('flasharr_ws_replay', {
      topics: ['system'],
      after: 0,
      duration_ms: 2000,
      max_events: 1,
    });
    assert.equal(wsBig.isError, false);
    assert.equal(wsBig.data.events[0].items[0].event.payload.length, 72_000);

    // 3c. live_only: true omits `after` cursor on wire
    const subCountBefore = mock.stats.wsSubscribes.length;
    const wsLiveOnly = await callTool('flasharr_ws_replay', {
      topics: ['acquisition'],
      live_only: true,
      duration_ms: 150,
    });
    assert.equal(wsLiveOnly.isError, false);
    const lastSub = mock.stats.wsSubscribes[subCountBefore];
    assert.equal(Object.prototype.hasOwnProperty.call(lastSub, 'after'), false);

    // 3d. Abrupt mid-frame TCP EOF rejects with truncation error instead of silent success
    const wsTruncated = await callTool('flasharr_ws_replay', {
      topics: ['search:truncate_test'],
      after: 0,
      duration_ms: 2000,
    });
    assert.equal(wsTruncated.isError, true);
    assert.match(wsTruncated.data.error, /abruptly mid-frame/);

    // 4. flasharr_library_debug (overview & profiles fan out across BOTH radarr and sonarr!)
    const libOverview = await callTool('flasharr_library_debug', { view: 'overview' });
    assert.equal(libOverview.isError, false);
    assert.equal(libOverview.data.tasks.items[0].name, 'rss_sync');
    assert.equal(libOverview.data.root_folders.length, 2, 'Must include both radarr and sonarr root folders');
    assert.ok(libOverview.data.root_folders.some((r) => r.library === 'radarr' && r.path === '/data/media/movies'));
    assert.ok(libOverview.data.root_folders.some((r) => r.library === 'sonarr' && r.path === '/data/media/tv'));

    const libMovies = await callTool('flasharr_library_debug', { view: 'movies', search: 'dune' });
    assert.equal(libMovies.isError, false);
    assert.equal(libMovies.data.returned, 1);
    assert.equal(libMovies.data.items[0].title, 'Dune: Part Two');

    const libProfiles = await callTool('flasharr_library_debug', { view: 'profiles', profile_id: 1 });
    assert.equal(libProfiles.isError, false);
    assert.equal(libProfiles.data.quality_profiles.length, 2, 'Must include both radarr and sonarr quality profiles');
    assert.ok(libProfiles.data.quality_profiles.some((p) => p.library === 'sonarr' && p.id === 4));
    assert.equal(libProfiles.data.profile_scoring_rules.viet_dub, 200);

    const libSonarrOnly = await callTool('flasharr_library_debug', { view: 'profiles', library: 'sonarr' });
    assert.equal(libSonarrOnly.isError, false);
    assert.equal(libSonarrOnly.data.quality_profiles.length, 1);
    assert.equal(libSonarrOnly.data.quality_profiles[0].library, 'sonarr');

    const tvRes = await callTool('flasharr_library_debug', { view: 'tv_resolve', tv_id: 95396 });
    assert.equal(tvRes.isError, false);
    assert.equal(tvRes.data.resolution.canonical_tvdb_id, 371980);

    const incCols = await callTool('flasharr_library_debug', { view: 'incomplete_collections' });
    assert.equal(incCols.isError, false);
    assert.equal(incCols.data.collections[0].name, 'Dune Collection');

    // 5. flasharr_search_explain (ephemeral search + live WS watcher + verdicts join + DELETE cleanup)
    const explained = await callTool('flasharr_search_explain', {
      title: 'Inception',
      media_type: 'movie',
      year: 2010,
      wait_ms: 3000,
    });
    assert.equal(explained.isError, false);
    assert.equal(explained.data.ephemeral_session, true);
    assert.equal(explained.data.cleaned_up, true);
    assert.equal(explained.data.summary.accepted, 1);
    assert.equal(explained.data.summary.rejected, 1);
    assert.equal(explained.data.rows[0].verdict.source_tier, 'fshare_vip');
    assert.equal(explained.data.rows[1].verdict.accepted, false);
    assert.deepEqual(mock.stats.deletedSearches, ['srch_mock_01']);

    // 6. flasharr_acquisitions_inspect
    const acqs = await callTool('flasharr_acquisitions_inspect', {});
    assert.equal(acqs.isError, false);
    assert.equal(acqs.data.returned, 3);
    assert.equal(acqs.data.active_seeding[0].acquisition_id, 'acq_bt_1');

    // 7. flasharr_plugin_probe (default summary mode MUST preserve PluginDto.ports!)
    const pluginsSummary = await callTool('flasharr_plugin_probe', {});
    assert.equal(pluginsSummary.isError, false);
    const fshareSummary = pluginsSummary.data.plugins.find((p) => p.plugin === 'fshare');
    assert.ok(fshareSummary, 'Expected fshare plugin in summary mode');
    assert.deepEqual(fshareSummary.ports, ['search_source', 'download_provider']);

    const pluginsFiltered = await callTool('flasharr_plugin_probe', { plugin: 'fshare' });
    assert.equal(pluginsFiltered.isError, false);
    assert.equal(pluginsFiltered.data.instances[0].secrets[0].set, true);
    assert.equal(pluginsFiltered.data.provider_statuses[0].last_check.healthy, true);

    // 8a. flasharr_safe_action MUST be blocked when FLASHARR_MCP_ALLOW_ACTIONS=false
    const blockedAction = await callTool('flasharr_safe_action', {
      action: 'run_task',
      task_name: 'rss_sync',
    });
    assert.equal(blockedAction.isError, true);
    assert.equal(blockedAction.data.code, 'ACTIONS_DISABLED');
    assert.equal(mock.stats.tasksRun.length, 0);

    // 8b. Protected host MUST block BOTH flasharr_safe_action AND flasharr_search_explain POST,
    //     even when caller passes an IPv6-mapped IPv4 URL (`[::ffff:127.0.0.1]:port`)!
    const protectedSrv = createFlasharrMcpServer({
      env: {
        FLASHARR_MCP_URL: mock.baseUrl,
        FLASHARR_MCP_API_KEY: mock.apiKey,
        FLASHARR_MCP_ALLOW_ACTIONS: 'true',
        FLASHARR_MCP_PROTECTED_HOSTS: `192.168.1.112:8484,${mock.host}`,
      },
    });
    const ipv6MappedUrl = `http://[::ffff:127.0.0.1]:${mock.port}`;
    const protectedRpc = await protectedSrv.handleParsedPayload({
      jsonrpc: '2.0',
      id: 11,
      method: 'tools/call',
      params: {
        name: 'flasharr_safe_action',
        arguments: { base_url: ipv6MappedUrl, action: 'run_task', task_name: 'rss_sync' },
      },
    });
    assert.equal(protectedRpc.result.isError, true);
    assert.equal(JSON.parse(protectedRpc.result.content[0].text).code, 'PROTECTED_HOST');
    assert.equal(mock.stats.tasksRun.length, 0);

    const protectedSearchRpc = await protectedSrv.handleParsedPayload({
      jsonrpc: '2.0',
      id: 110,
      method: 'tools/call',
      params: {
        name: 'flasharr_search_explain',
        arguments: { base_url: ipv6MappedUrl, title: 'Inception' },
      },
    });
    assert.equal(protectedSearchRpc.result.isError, true);
    assert.equal(JSON.parse(protectedSearchRpc.result.content[0].text).code, 'PROTECTED_HOST');

    // 8c. flasharr_safe_action succeeds when FLASHARR_MCP_ALLOW_ACTIONS=true on non-protected host
    const actionSrv = createFlasharrMcpServer({
      env: {
        FLASHARR_MCP_URL: mock.baseUrl,
        FLASHARR_MCP_API_KEY: mock.apiKey,
        FLASHARR_MCP_ALLOW_ACTIONS: 'true',
      },
    });
    const allowedRpc = await actionSrv.handleParsedPayload({
      jsonrpc: '2.0',
      id: 12,
      method: 'tools/call',
      params: {
        name: 'flasharr_safe_action',
        arguments: { action: 'run_task', task_name: 'rss_sync' },
      },
    });
    assert.ok(!allowedRpc.result.isError);
    assert.deepEqual(mock.stats.tasksRun, ['rss_sync']);

    const pauseRpc = await actionSrv.handleParsedPayload({
      jsonrpc: '2.0',
      id: 13,
      method: 'tools/call',
      params: {
        name: 'flasharr_safe_action',
        arguments: { action: 'pause_acquisition', acquisition_id: 'acq_bt_1' },
      },
    });
    assert.ok(!pauseRpc.result.isError);
    assert.deepEqual(mock.stats.pausedAcquisitions, ['acq_bt_1']);
  } finally {
    await mock.close();
  }
});

// ============================================================================
// 4. Real HTTPS + WSS (TLS) End-to-End Verification With Custom CA
// ============================================================================

test('HTTPS REST and WSS (TLS) /api/ws upgrade work end-to-end with verified CA certificate', async (t) => {
  const certDir = fs.mkdtempSync(path.join(os.tmpdir(), 'flasharr-mcp-tls-'));
  const keyPath = path.join(certDir, 'key.pem');
  const certPath = path.join(certDir, 'cert.pem');

  try {
    execFileSync(
      'openssl',
      [
        'req',
        '-x509',
        '-newkey',
        'rsa:2048',
        '-nodes',
        '-keyout',
        keyPath,
        '-out',
        certPath,
        '-days',
        '1',
        '-subj',
        '/CN=127.0.0.1',
        '-addext',
        'subjectAltName=IP:127.0.0.1,DNS:localhost',
      ],
      { stdio: 'ignore', timeout: 5000 },
    );
  } catch {
    fs.rmSync(certDir, { recursive: true, force: true });
    t.skip('openssl CLI unavailable for ephemeral TLS test certificate generation');
    return;
  }

  const tlsMock = await startMockFlasharrV3({
    tls: {
      key: fs.readFileSync(keyPath),
      cert: fs.readFileSync(certPath),
    },
  });

  try {
    // Without CA, strict TLS verification MUST reject the self-signed certificate
    const untrustedClient = createFlasharrClient({
      FLASHARR_MCP_URL: tlsMock.baseUrl,
      FLASHARR_MCP_API_KEY: tlsMock.apiKey,
    });
    await assert.rejects(() => untrustedClient.request('GET', '/api/health'));

    // With FLASHARR_MCP_TLS_CA_FILE, both https:// REST and wss:// WebSocket succeed!
    const tlsSrv = createFlasharrMcpServer({
      env: {
        FLASHARR_MCP_URL: tlsMock.baseUrl,
        FLASHARR_MCP_API_KEY: tlsMock.apiKey,
        FLASHARR_MCP_TLS_CA_FILE: certPath,
      },
    });

    const docRes = await tlsSrv.handleParsedPayload({
      jsonrpc: '2.0',
      id: 1,
      method: 'tools/call',
      params: { name: 'flasharr_doctor', arguments: {} },
    });
    assert.ok(!docRes.result.isError);
    assert.equal(JSON.parse(docRes.result.content[0].text).health.status, 'ok');

    const wssRes = await tlsSrv.handleParsedPayload({
      jsonrpc: '2.0',
      id: 2,
      method: 'tools/call',
      params: {
        name: 'flasharr_ws_replay',
        arguments: { topics: ['acquisition'], after: 0, duration_ms: 1500, max_events: 1 },
      },
    });
    assert.ok(!wssRes.result.isError, wssRes.result.content[0].text);
    const wssData = JSON.parse(wssRes.result.content[0].text);
    assert.equal(wssData.events[0].items[0].event.id, 'acq_bt_1');
  } finally {
    await tlsMock.close();
    fs.rmSync(certDir, { recursive: true, force: true });
  }
});

// ============================================================================
// 5. Local Repo Vibecoding, CSS Hygiene & Non-Destructive ts_bindings Tests
// ============================================================================

test('Local vibecoding tools parse routes, DTOs, tokens, zero-false-positive CSS lints, and non-destructive ts_bindings', async () => {
  const mock = await startMockFlasharrV3();
  try {
    const srv = createFlasharrMcpServer({
      env: { FLASHARR_MCP_URL: mock.baseUrl },
    });

    const callTool = async (name, args = {}) => {
      const rpc = await srv.handleParsedPayload({
        jsonrpc: '2.0',
        id: 20,
        method: 'tools/call',
        params: { name, arguments: args },
      });
      return {
        isError: Boolean(rpc.result.isError),
        data: JSON.parse(rpc.result.content[0].text),
      };
    };

    // 9. flasharr_api_contract
    const contract = await callTool('flasharr_api_contract', {
      search: 'doctor',
      dto: 'SystemDoctorReportDto',
    });
    assert.equal(contract.isError, false);
    assert.ok(contract.data.total_registered_routes >= 115, 'Expected 115+ registered backend routes');
    assert.ok(
      contract.data.routes.some((r) => r.verb === 'GET' && r.path === '/api/system/doctor'),
    );
    assert.ok(contract.data.dto_definitions.SystemDoctorReportDto.includes('overall_status'));
    assert.ok(
      contract.data.dto_definitions.DoctorCheckDto,
      'Must inline referenced sibling ts-rs DTO DoctorCheckDto',
    );
    assert.ok(
      contract.data.frontend_call_sites.some((c) => c.file.includes('frontend/src/lib/api/p0.ts')),
    );

    const probeSearch = await callTool('flasharr_api_contract', { search: '/api/probe' });
    assert.equal(probeSearch.data.matched_routes_count, 0);

    const traversalDto = await callTool('flasharr_api_contract', { dto: '../../etc/passwd' });
    assert.equal(traversalDto.isError, true);

    // 10. flasharr_ui_kit (--cui-* score tokens, --ux-* bridge tokens, Button contract)
    const uiKit = await callTool('flasharr_ui_kit', {
      category: 'score',
      component: 'Button',
    });
    assert.equal(uiKit.isError, false);
    assert.ok(uiKit.data.tokens.some((t) => t.name === '--cui-score-elite'));
    assert.equal(uiKit.data.component_contract.component, 'Button');
    assert.ok(
      uiKit.data.component_contract.script_blocks.some((b) => b.includes('ButtonVariant')),
    );

    const uxBridge = await callTool('flasharr_ui_kit', { category: 'ux_bridge' });
    assert.equal(uxBridge.isError, false);
    assert.ok(uxBridge.data.tokens.some((t) => t.name === '--ux-accent'));

    const badComp = await callTool('flasharr_ui_kit', { component: '../stores/toast' });
    assert.equal(badComp.isError, true);

    // 11. flasharr_check_fast (architecture via isolated passing repo + non-destructive ts_bindings on compile error)
    assert.equal(stripAnsi('\u001b[31mError\u001b[39m: bad type'), 'Error: bad type');
    const passArchRepo = fs.mkdtempSync(path.join(os.tmpdir(), 'flasharr-mcp-arch-ok-'));
    try {
      const scriptsDir = path.join(passArchRepo, 'scripts');
      fs.mkdirSync(scriptsDir, { recursive: true });
      fs.writeFileSync(
        path.join(scriptsDir, 'check-architecture.sh'),
        '#!/usr/bin/env bash\necho "architecture check: ok"\n',
        { mode: 0o755 },
      );
      const archSrv = createFlasharrMcpServer({
        env: { FLASHARR_MCP_REPO_ROOT: passArchRepo },
      });
      const checkFastRpc = await archSrv.handleParsedPayload({
        jsonrpc: '2.0',
        id: 76,
        method: 'tools/call',
        params: { name: 'flasharr_check_fast', arguments: { checks: ['architecture'] } },
      });
      const checkFastData = JSON.parse(checkFastRpc.result.content[0].text);
      assert.equal(Boolean(checkFastRpc.result.isError), false);
      assert.equal(checkFastData.all_passed, true);
      assert.equal(checkFastData.results[0].check, 'architecture');
    } finally {
      fs.rmSync(passArchRepo, { recursive: true, force: true });
    }

    const badCheck = await callTool('flasharr_check_fast', { checks: ['rm -rf /'] });
    assert.equal(badCheck.isError, true);

    // Verify `ts_bindings` NEVER deletes working-tree generated files when cargo fails!
    const fakeRepo = fs.mkdtempSync(path.join(os.tmpdir(), 'flasharr-mcp-nondestructive-'));
    try {
      const fakeGenDir = path.join(fakeRepo, 'frontend/src/lib/api/generated');
      const fakeBackendDir = path.join(fakeRepo, 'backend');
      fs.mkdirSync(fakeGenDir, { recursive: true });
      fs.mkdirSync(fakeBackendDir, { recursive: true });
      const sentinelDto = path.join(fakeGenDir, 'PreciousDto.ts');
      fs.writeFileSync(sentinelDto, 'export type PreciousDto = { id: string };\n');
      // Intentionally broken Cargo.toml so cargo test fails immediately
      fs.writeFileSync(path.join(fakeBackendDir, 'Cargo.toml'), '[package\nbroken_toml');

      const fakeSrv = createFlasharrMcpServer({
        env: { FLASHARR_MCP_REPO_ROOT: fakeRepo },
      });
      const tsFailRpc = await fakeSrv.handleParsedPayload({
        jsonrpc: '2.0',
        id: 77,
        method: 'tools/call',
        params: { name: 'flasharr_check_fast', arguments: { checks: ['ts_bindings'] } },
      });
      assert.equal(tsFailRpc.result.isError, true);
      assert.equal(
        fs.existsSync(sentinelDto),
        true,
        'Working-tree generated DTOs must NEVER be deleted when cargo compile fails!',
      );
    } finally {
      fs.rmSync(fakeRepo, { recursive: true, force: true });
    }

    // 12. flasharr_ui_probe: full workspace static scan (0 false positives on valid color-mix%!) + HTTP SPA probe
    const fullUiProbe = await callTool('flasharr_ui_probe', {});
    assert.equal(fullUiProbe.isError, false);
    assert.ok(fullUiProbe.data.matched_routes >= 15);
    assert.ok(fullUiProbe.data.scanned_shared_files_count >= 40, 'Must scan shared frontend/src/lib & core-ui files');
    assert.equal(
      fullUiProbe.data.static_guardrail_issues_count,
      0,
      `Expected 0 false positives on production workspace, got: ${JSON.stringify(fullUiProbe.data.routes.filter((r) => r.issues.length > 0))}`,
    );

    // Synthetic linter unit test: catches real violations while ignoring color-mix% and <script> strings
    const lintDir = fs.mkdtempSync(path.join(os.tmpdir(), 'flasharr-mcp-lint-'));
    try {
      const compFile = path.join(lintDir, 'frontend/src/lib/components/BadWidget.svelte');
      fs.mkdirSync(path.dirname(compFile), { recursive: true });
      fs.writeFileSync(
        compFile,
        `<script lang="ts">
          // fetch('/api/ignored-in-comment')
          const literalNotCss = "var(--cui-primary)80";
          fetch('/api/bad-direct-call');
          const ws = new WebSocket('ws://127.0.0.1/api/ws');
        </script>
        <div style="background: color-mix(in srgb, var(--cui-primary) 16%, transparent)">ok</div>
        <style>
          .ok { border-color: color-mix(in srgb, var(--cui-primary) 42%, transparent); }
          .bad1 { background: var(--cui-primary)08; }
          .bad2 { box-shadow: 0 0 8px var(--cui-primary) 4d; }
          @media (prefers-color-scheme: light) { .bad3 { color: #000; } }
        </style>`,
      );
      const foundIssues = lintFrontendFile(lintDir, compFile);
      const rulesHit = foundIssues.map((i) => i.rule);
      assert.deepEqual(rulesHit, [
        'single-fetch-gateway',
        'single-ws-gateway',
        'cui-color-mix-alpha',
        'cui-color-mix-alpha',
        'cyber-dark-only-theme',
      ]);
    } finally {
      fs.rmSync(lintDir, { recursive: true, force: true });
    }

    const uiProbe = await callTool('flasharr_ui_probe', {
      route: '/discover',
      probe_http: true,
    });
    assert.equal(uiProbe.isError, false);
    assert.equal(uiProbe.data.matched_routes, 1);
    assert.equal(uiProbe.data.http_probe.is_html_shell, true);
    assert.equal(uiProbe.data.http_probe.html_title, 'Flasharr Cyber-Dark');
    assert.equal(uiProbe.data.http_probe.api_404_returns_json, true);

    // MCP Resources read check
    const readRoutesRes = await srv.handleParsedPayload({
      jsonrpc: '2.0',
      id: 21,
      method: 'resources/read',
      params: { uri: 'flasharr://api/routes' },
    });
    const parsedRoutes = JSON.parse(readRoutesRes.result.contents[0].text);
    assert.ok(Array.isArray(parsedRoutes) && parsedRoutes.length >= 115);
  } finally {
    await mock.close();
  }
});

// ============================================================================
// 6. Read-Only Live Staging Smoke Check Against `http://192.168.1.112:8686`
// ============================================================================

test('Live read-only diagnostic smoke test against http://192.168.1.112:8686 (when reachable)', async (t) => {
  const liveUrl = 'http://192.168.1.112:8686';
  const probeClient = createFlasharrClient({ FLASHARR_MCP_URL: liveUrl });
  try {
    const health = await probeClient.request('GET', '/api/health', {
      baseUrl: liveUrl,
      includeAuth: false,
      timeoutMs: 2500,
    });
    if (!health.ok) {
      t.skip(`Live instance at ${liveUrl} returned HTTP ${health.status}`);
      return;
    }
  } catch {
    t.skip(`Live instance at ${liveUrl} is not reachable from current network`);
    return;
  }

  const srv = createFlasharrMcpServer({
    env: {
      FLASHARR_MCP_URL: liveUrl,
      FLASHARR_MCP_ALLOW_ACTIONS: 'false',
    },
  });

  const docRes = await srv.handleParsedPayload({
    jsonrpc: '2.0',
    id: 100,
    method: 'tools/call',
    params: { name: 'flasharr_doctor', arguments: {} },
  });
  assert.ok(!docRes.result.isError);
  const doc = JSON.parse(docRes.result.content[0].text);
  assert.equal(doc.health.status, 'ok');
  assert.equal(doc.health.version, '3.0.0');
  assert.ok(Array.isArray(doc.capabilities.features));

  const uiRes = await srv.handleParsedPayload({
    jsonrpc: '2.0',
    id: 101,
    method: 'tools/call',
    params: { name: 'flasharr_ui_probe', arguments: { route: '/', probe_http: true } },
  });
  assert.ok(!uiRes.result.isError);
  const ui = JSON.parse(uiRes.result.content[0].text);
  assert.equal(ui.http_probe.spa_status, 200);
  assert.equal(ui.http_probe.is_html_shell, true);
  assert.equal(ui.http_probe.api_404_returns_json, true);
});

// ============================================================================
// 7. Full End-to-End Verification Against Real Compiled `flasharr` Rust Binary
// ============================================================================

test('All authenticated MCP tools work against real compiled flasharr Rust binary (SQLite + Axum + /api/ws)', async (t) => {
  const repoRoot = path.resolve(__dirname, '..', '..');
  const candidates = [
    process.env.FLASHARR_BIN,
    path.join(repoRoot, 'backend/target/release/flasharr'),
    path.join(repoRoot, 'backend/target/debug/flasharr'),
  ].filter(Boolean);
  const binPath = candidates.find((p) => fs.existsSync(p));
  if (!binPath) {
    t.skip('No precompiled flasharr binary found in backend/target/{release,debug}/flasharr');
    return;
  }

  const tempRoot = fs.mkdtempSync(path.join(os.tmpdir(), 'flasharr-mcp-realbin-'));
  const dataDir = path.join(tempRoot, 'appdata');
  const dlDir = path.join(tempRoot, 'downloads');
  const moviesDir = path.join(tempRoot, 'movies');
  const tvDir = path.join(tempRoot, 'tv');
  const staticDir = path.join(tempRoot, 'static');
  for (const d of [dataDir, dlDir, moviesDir, tvDir, staticDir]) {
    fs.mkdirSync(d, { recursive: true });
  }
  fs.writeFileSync(
    path.join(staticDir, 'index.html'),
    '<!doctype html><html><head><title>Flasharr Real Binary</title></head><body></body></html>',
  );

  const port = await new Promise((resolve, reject) => {
    const srv = net.createServer();
    srv.once('error', reject);
    srv.listen(0, '127.0.0.1', () => {
      const p = srv.address().port;
      srv.close(() => resolve(p));
    });
  });

  const baseUrl = `http://127.0.0.1:${port}`;
  const proc = spawn(binPath, [], {
    cwd: repoRoot,
    env: {
      ...process.env,
      FLASHARR_PORT: String(port),
      FLASHARR_APPDATA_DIR: dataDir,
      FLASHARR_STATIC_DIR: staticDir,
      FLASHARR_AUTH_MODE: 'builtin',
      FLASHARR_COOKIE_SECURE: 'false',
      RUST_LOG: 'info',
    },
    stdio: ['ignore', 'pipe', 'pipe'],
  });

  try {
    // Wait for /api/health
    const deadline = Date.now() + 15_000;
    let ready = false;
    while (Date.now() < deadline) {
      try {
        const r = await fetch(`${baseUrl}/api/health`, { signal: AbortSignal.timeout(1000) });
        if (r.status === 200) {
          ready = true;
          break;
        }
      } catch {
        // booting
      }
      await new Promise((r) => setTimeout(r, 120));
    }
    assert.ok(ready, 'Real flasharr binary failed to answer /api/health within 15s');

    // Run first-time setup to obtain a real generated X-Api-Key
    const setupRes = await fetch(`${baseUrl}/api/setup`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({
        username: 'mcpadmin',
        password: 'flasharr-mcp-e2e-password-2026',
      }),
    });
    assert.equal(setupRes.status, 200);
    const setupJson = await setupRes.json();
    const realApiKey = setupJson.api_key;
    assert.ok(typeof realApiKey === 'string' && realApiKey.length >= 16);

    // Configure roots so System Doctor & storage checks probe real directories
    await fetch(`${baseUrl}/api/settings/downloads`, {
      method: 'PUT',
      headers: { 'Content-Type': 'application/json', 'X-Api-Key': realApiKey },
      body: JSON.stringify({
        download_root: dlDir,
        max_concurrent: 2,
        speed_limit_kib: null,
        segments_per_file: 4,
        max_reassign_kib: 512,
        auto_speed_up: false,
      }),
    });
    await fetch(`${baseUrl}/api/settings/library`, {
      method: 'PUT',
      headers: { 'Content-Type': 'application/json', 'X-Api-Key': realApiKey },
      body: JSON.stringify({
        movies_root: moviesDir,
        series_root: tvDir,
        link_kind: 'hardlink',
        symlink_real_base: null,
      }),
    });

    const srv = createFlasharrMcpServer({
      env: {
        FLASHARR_MCP_URL: baseUrl,
        FLASHARR_MCP_API_KEY: realApiKey,
        FLASHARR_MCP_ALLOW_ACTIONS: 'true',
      },
    });

    const callTool = async (name, args = {}) => {
      const rpc = await srv.handleParsedPayload({
        jsonrpc: '2.0',
        id: 500,
        method: 'tools/call',
        params: { name, arguments: args },
      });
      return {
        isError: Boolean(rpc.result?.isError),
        data: JSON.parse(rpc.result.content[0].text),
      };
    };

    // 1. Authenticated flasharr_doctor against real System Doctor
    const doc = await callTool('flasharr_doctor');
    assert.equal(doc.isError, false);
    assert.ok(doc.data.authenticated_diagnostics, 'Real /api/system/doctor must respond');
    assert.ok(
      doc.data.authenticated_diagnostics.checks.some((c) => c.id === 'hardlink-topology'),
    );
    assert.equal(doc.data.storage.length, 3);

    // 2. flasharr_logs_query against real tracing ring buffer
    const logs = await callTool('flasharr_logs_query', { limit: 20 });
    assert.equal(logs.isError, false);
    assert.ok(logs.data.returned >= 1);

    // 3. flasharr_ws_replay against real Axum /api/ws (replays settings_changed events from PUT /api/settings/*!)
    const ws = await callTool('flasharr_ws_replay', {
      topics: ['settings', 'acquisition'],
      after: 0,
      duration_ms: 800,
      max_events: 2,
    });
    assert.equal(ws.isError, false);
    assert.equal(ws.data.subscribed.length, 2);
    assert.ok(
      ws.data.events.some((b) =>
        b.items.some((it) => it.event.kind === 'settings_changed'),
      ),
      'Expected replayed settings_changed event from real EventBus over /api/ws',
    );

    // Add distinct Radarr and Sonarr root folders so multi-library fan-out is exercised against the real binary!
    await fetch(`${baseUrl}/api/arr/config/root-folders?library=radarr`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json', 'X-Api-Key': realApiKey },
      body: JSON.stringify({ path: moviesDir }),
    });
    await fetch(`${baseUrl}/api/arr/config/root-folders?library=sonarr`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json', 'X-Api-Key': realApiKey },
      body: JSON.stringify({ path: tvDir }),
    });

    // 4. flasharr_library_debug (overview must return BOTH radarr & sonarr root folders; profiles must tag shared/per-lib)
    const libOverview = await callTool('flasharr_library_debug', { view: 'overview' });
    assert.equal(libOverview.isError, false);
    assert.ok(
      libOverview.data.root_folders.some((r) => r.library === 'radarr' && r.path === moviesDir),
      'Expected radarr root folder from real binary',
    );
    assert.ok(
      libOverview.data.root_folders.some((r) => r.library === 'sonarr' && r.path === tvDir),
      'Expected sonarr root folder from real binary',
    );

    const lib = await callTool('flasharr_library_debug', { view: 'profiles', profile_id: 1 });
    assert.equal(lib.isError, false);
    assert.ok(lib.data.quality_profiles.length >= 3);
    assert.ok(
      lib.data.quality_profiles.every(
        (p) => Array.isArray(p.libraries) && p.libraries.includes('radarr') && p.libraries.includes('sonarr'),
      ),
      'Seeded quality profiles on real binary apply to both radarr and sonarr',
    );
    assert.ok(Array.isArray(lib.data.trash_guide_presets));

    // 5. flasharr_search_explain ephemeral search against real SearchService + /api/ws + /verdicts
    const searchExplain = await callTool('flasharr_search_explain', {
      title: 'Inception',
      media_type: 'movie',
      year: 2010,
      wait_ms: 3000,
    });
    assert.equal(searchExplain.isError, false);
    assert.equal(searchExplain.data.ephemeral_session, true);
    assert.equal(searchExplain.data.cleaned_up, true);
    assert.equal(searchExplain.data.verdicts_endpoint_error, null);

    // 6. flasharr_acquisitions_inspect & flasharr_plugin_probe (verify real PluginDto.ports!)
    const acqs = await callTool('flasharr_acquisitions_inspect');
    assert.equal(acqs.isError, false);
    assert.ok(Array.isArray(acqs.data.items));

    const plugins = await callTool('flasharr_plugin_probe');
    assert.equal(plugins.isError, false);
    assert.ok(plugins.data.available_plugin_count >= 5);
    assert.ok(
      plugins.data.plugins.every((p) => Array.isArray(p.ports)) &&
        plugins.data.plugins.some(
          (p) => p.ports.includes('link_resolver') || p.ports.includes('search_source'),
        ),
      'Compiled plugins from real binary must preserve PluginDto.ports in summary mode',
    );

    // 7. flasharr_safe_action run_task against real EmbeddedArrScheduler
    const runTask = await callTool('flasharr_safe_action', {
      action: 'run_task',
      task_name: 'air_date_gates',
    });
    assert.equal(runTask.isError, false);
    assert.match(runTask.data.result.id, /embedded:/);
  } finally {
    proc.kill('SIGTERM');
    await new Promise((resolve) => {
      const tmr = setTimeout(() => {
        proc.kill('SIGKILL');
        resolve();
      }, 3000);
      proc.once('exit', () => {
        clearTimeout(tmr);
        resolve();
      });
    });
    fs.rmSync(tempRoot, { recursive: true, force: true });
  }
});

// ============================================================================
// 6. Diagnostics Analytics, Health Monitor, Dubbing & Config Inspector Tests
// ============================================================================

test('diagnostics analytics normalize log storms, detect stalls, cluster errors, and rank incidents', () => {
  const normalized = normalizeLogMessage(
    'a download step failed acquisition=d062a0de45c4e656aa9966d8d6ca4daf retry_after=60s url=https://torrentio.strem.fun/resolve/torbox/abc123',
  );
  assert.ok(normalized.includes('<id>'));
  assert.ok(normalized.includes('<dur>'));
  assert.ok(normalized.includes('https://torrentio.strem.fun/<path>'));

  const patterns = summarizeLogPatterns([
    { timestamp_ms: 1000, level: 'WARN', target: 'acq', message: 'HTTP 429 id=aaaaaaaaaaaa' },
    { timestamp_ms: 2000, level: 'WARN', target: 'acq', message: 'HTTP 429 id=bbbbbbbbbbbb' },
    { timestamp_ms: 3000, level: 'ERROR', target: 'engine', message: 'TCP reset' },
  ]);
  assert.equal(patterns[0].level, 'ERROR');
  assert.equal(patterns[1].count, 2);

  const nowMs = 1_000_000;
  const acqAnalysis = analyzeAcquisitions(
    [
      {
        id: 'st1',
        title: 'Doraemon.mkv',
        state: 'downloading',
        provider_label: 'Fshare',
        updated_at: nowMs - 150_000,
        progress: { done_bytes: 700, total_bytes: 2000, bytes_per_sec: 0 },
      },
      {
        id: 'rl1',
        title: 'Bluey.S02E01.mkv',
        state: 'failed',
        provider_label: 'Direct HTTP',
        updated_at: nowMs - 10_000,
        error: { class: 'rate_limited', message: 'Direct HTTP: link probe answered HTTP 429' },
      },
      {
        id: 'rl2',
        title: 'Bluey.S02E02.mkv',
        state: 'waiting',
        provider_label: 'Direct HTTP',
        updated_at: nowMs - 10_000,
        error: { class: 'rate_limited', message: 'Direct HTTP: link probe answered HTTP 429' },
      },
    ],
    { nowMs, stallThresholdSecs: 90, maxConcurrent: 3, deltaById: new Map([['st1', 0]]) },
  );
  assert.equal(acqAnalysis.suspected_stalls.length, 1);
  assert.equal(acqAnalysis.suspected_stalls[0].delta_bytes, 0);
  assert.equal(acqAnalysis.slot_utilization.all_slots_idle, true);
  assert.equal(acqAnalysis.error_clusters[0].count, 2);

  const reviewSummary = summarizeDubbingReviewItems([
    { id: '1', reason: 'cps', speaker_id: 'UNKNOWN' },
    { id: '2', reason: 'cps' },
    { id: '3', reasons: ['overlap'] },
  ]);
  assert.equal(reviewSummary.total, 3);
  assert.equal(reviewSummary.by_reason.cps, 2);
  assert.equal(reviewSummary.by_reason.unknown_speaker, 1);
  assert.equal(reviewSummary.by_reason.overlap, 1);

  const report = buildHealthIncidents({
    target: 'http://127.0.0.1:8686',
    health: { status: 'ok' },
    healthLatencyMs: 50,
    acquisitionsAnalysis: acqAnalysis,
    logHotspots: patterns,
    dubbing: { enabled: true, api_key_set: false },
  });
  assert.equal(report.overall_status, 'degraded');
  assert.ok(report.incidents.some((i) => i.category === 'dubbing'));
  assert.ok(report.incidents.some((i) => i.category === 'acquisitions'));
  assert.ok(report.incidents.some((i) => i.category === 'logs'));
});

test('health_monitor, dubbing_debug, config_inspect, upgraded live tools, and safe actions work', async () => {
  const mock = await startMockFlasharrV3();
  try {
    const srv = createFlasharrMcpServer({
      env: {
        FLASHARR_MCP_URL: mock.baseUrl,
        FLASHARR_MCP_API_KEY: mock.apiKey,
        FLASHARR_MCP_ALLOW_ACTIONS: 'true',
      },
    });
    const callTool = async (name, args = {}) => {
      const rpc = await srv.handleParsedPayload({
        jsonrpc: '2.0',
        id: 300,
        method: 'tools/call',
        params: { name, arguments: args },
      });
      return {
        isError: Boolean(rpc.result.isError),
        data: JSON.parse(rpc.result.content[0].text),
      };
    };

    // flasharr_health_monitor with live probe + sample_window_ms
    const monitor = await callTool('flasharr_health_monitor', {
      live: true,
      sample_window_ms: 500,
    });
    assert.equal(monitor.isError, false);
    assert.equal(monitor.data.live_probe_used, true);
    assert.equal(mock.stats.liveDoctorCalls, 1);
    assert.equal(monitor.data.overall_status, 'degraded');
    assert.equal(monitor.data.sample_window.sampled_items, 1);
    assert.equal(monitor.data.sample_window.zero_delta_in_window, 1);
    assert.ok(monitor.data.acquisitions.suspected_stalls.length === 1);
    assert.ok(monitor.data.acquisitions.error_clusters.length === 1);
    assert.ok(monitor.data.latency_ms.health >= 0);

    // upgraded flasharr_doctor with live + triage
    const doctor = await callTool('flasharr_doctor', { live: true, only_issues: true });
    assert.equal(doctor.isError, false);
    assert.equal(doctor.data.triage.live_probe_used, true);
    assert.equal(doctor.data.triage.dubbing.healthy, true);

    // flasharr_dubbing_debug across views + traversal guard
    const dubOverview = await callTool('flasharr_dubbing_debug', { view: 'overview' });
    assert.equal(dubOverview.isError, false);
    assert.equal(dubOverview.data.settings.api_key_set, true);
    assert.equal(dubOverview.data.health.version, '2.2');

    const dubBatch = await callTool('flasharr_dubbing_debug', {
      view: 'batch_detail',
      batch_id: 'batch_1',
    });
    assert.equal(dubBatch.isError, false);
    assert.equal(dubBatch.data.batch.id, 'batch_1');

    const dubCues = await callTool('flasharr_dubbing_debug', {
      view: 'job_cues',
      job_id: 'job_1',
    });
    assert.equal(dubCues.isError, false);
    assert.equal(dubCues.data.cue_count, 2);
    assert.equal(dubCues.data.review_summary.by_reason.unknown_speaker, 1);

    const dubVoices = await callTool('flasharr_dubbing_debug', { view: 'voices', provider: 'vibi' });
    assert.equal(dubVoices.isError, false);
    assert.equal(dubVoices.data.voices.items.length, 1);

    const dubRoster = await callTool('flasharr_dubbing_debug', {
      view: 'roster',
      scope_key: 'series:tmdb:1234',
    });
    assert.equal(dubRoster.isError, false);
    assert.ok(dubRoster.data.roster);

    const badBatch = await callTool('flasharr_dubbing_debug', {
      view: 'batch_detail',
      batch_id: '../secret',
    });
    assert.equal(badBatch.isError, true);

    // flasharr_config_inspect across settings, catalog, subtitles
    const cfgSettings = await callTool('flasharr_config_inspect', { view: 'settings' });
    assert.equal(cfgSettings.isError, false);
    assert.equal(cfgSettings.data.sections.downloads.max_concurrent, 3);

    const cfgCatalog = await callTool('flasharr_config_inspect', { view: 'catalog' });
    assert.equal(cfgCatalog.isError, false);
    assert.equal(cfgCatalog.data.sync_status.indexed_items, 1200);

    const cfgSubs = await callTool('flasharr_config_inspect', { view: 'subtitles', file_id: 42 });
    assert.equal(cfgSubs.isError, false);
    assert.equal(cfgSubs.data.tracks[0].language, 'vi');

    // upgraded flasharr_logs_query
    const logs = await callTool('flasharr_logs_query', {
      level: 'WARN',
      exclude_search: 'fshare',
      compact: true,
    });
    assert.equal(logs.isError, false);
    assert.equal(logs.data.entries.length, 1);
    assert.equal(logs.data.top_patterns.length, 1);

    // upgraded flasharr_ws_replay (dubbing topic + event_kind filter)
    const wsDub = await callTool('flasharr_ws_replay', {
      topics: ['dubbing', 'acquisition'],
      after: 0,
      duration_ms: 250,
      event_kind: 'acquisition_changed',
    });
    assert.equal(wsDub.isError, false);
    assert.equal(wsDub.data.event_kind_filter, 'acquisition_changed');

    // upgraded flasharr_acquisitions_inspect
    const acqProblems = await callTool('flasharr_acquisitions_inspect', {
      only_problems: true,
      stall_threshold_secs: 60,
    });
    assert.equal(acqProblems.isError, false);
    assert.equal(acqProblems.data.returned, 2);
    assert.equal(acqProblems.data.diagnostics.slot_utilization.max_concurrent, 3);

    // upgraded flasharr_search_explain
    const srch = await callTool('flasharr_search_explain', {
      title: 'Inception',
      force_refresh: true,
      only_rejected: true,
      wait_ms: 1000,
    });
    assert.equal(srch.isError, false);
    assert.equal(srch.data.rows.length, 1);
    assert.equal(srch.data.rows[0].verdict.accepted, false);

    // upgraded flasharr_plugin_probe
    const plugins = await callTool('flasharr_plugin_probe', {
      live_check: true,
      only_unhealthy: true,
    });
    assert.equal(plugins.isError, false);
    assert.equal(plugins.data.health_summary.live_probe_used, true);
    assert.equal(plugins.data.provider_statuses.length, 0);

    // upgraded flasharr_safe_action
    const retryFile = await callTool('flasharr_safe_action', {
      action: 'retry_file_import',
      acquisition_id: 'acq_bt_1',
      file_name: 'Inception.mkv',
    });
    assert.equal(retryFile.isError, false);
    assert.deepEqual(mock.stats.fileImportRetries, ['Inception.mkv']);

    const batchRetry = await callTool('flasharr_safe_action', {
      action: 'batch_retry_acquisitions',
      acquisition_ids: ['acq_429_1', 'acq_stalled_1'],
    });
    assert.equal(batchRetry.isError, false);
    assert.equal(mock.stats.batchRetries[0].action, 'retry');
    assert.deepEqual(mock.stats.batchRetries[0].ids, ['acq_429_1', 'acq_stalled_1']);
  } finally {
    await mock.close();
  }
});
