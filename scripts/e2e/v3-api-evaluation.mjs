#!/usr/bin/env node
/**
 * Flasharr v3.0.0 — Deep Multi-Subsystem API & WebSocket Evaluation Suite
 *
 * Spawns the real compiled `flasharr` server binary against an isolated ephemeral
 * filesystem (`data/`, `downloads/`, `movies/`, `tv/`) and an in-process Node 22
 * `http.createServer` mock upstream suite on `127.0.0.1:0` (Range-capable 206
 * 4 MiB video host, throttled stream host, Torznab XML indexer, YTS JSON mirror,
 * Radarr v3, Sonarr v3, Subdl/OpenSubtitles/Podnapisi `.zip` Vietnamese UTF-8
 * subtitle host, and Jellyfin + Emby media servers).
 *
 * Evaluates 10 deep end-to-end scenarios over live HTTP & WebSocket with byte-exact
 * SHA-256 verification, WebSocket `after=<seq>` delta replay, pure-Rust MediaProbe
 * & Unpackerr `.zip` archive extraction, disguised `MZ` malware rejection,
 * idempotent *arr migration, Bazarr-lite VI/EN subtitles, Jellyfin/Emby mapped
 * refresh hooks, automation loops, and a 30-request concurrent stress burst.
 *
 * Usage:
 *   node scripts/e2e/v3-api-evaluation.mjs
 *   FLASHARR_BIN=/path/to/flasharr node scripts/e2e/v3-api-evaluation.mjs
 */

import assert from 'node:assert/strict';
import { execFileSync, spawn } from 'node:child_process';
import { createHash } from 'node:crypto';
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
import http from 'node:http';
import net from 'node:net';
import os from 'node:os';
import path from 'node:path';
import { performance } from 'node:perf_hooks';
import { fileURLToPath } from 'node:url';
import zlib from 'node:zlib';

const __filename = fileURLToPath(import.meta.url);
const __dirname = path.dirname(__filename);
const REPO_ROOT = path.resolve(__dirname, '..', '..');

const ADMIN_USER = 'admin';
const ADMIN_PASS = 'flasharr-v3-deep-e2e-password-2026';
const SUBDL_API_KEY = 'subdl-v3-secret-key-9911';
const OPENSUB_API_KEY = 'opensub-v3-secret-key-8822';
const TORZNAB_API_KEY = 'torznab-v3-secret-key-7733';
const JELLYFIN_TOKEN = 'jellyfin-v3-secret-token-6644';
const EMBY_TOKEN = 'emby-v3-secret-token-5533';
const RADARR_API_KEY = 'radarr-v3-secret-key-4422';
const SONARR_API_KEY = 'sonarr-v3-secret-key-3311';
const VIET_SRT_LINE = 'Xin chào thế giới — Tiếng Việt có dấu';

const FOUR_MIB = 4 * 1024 * 1024; // 4,194,304 bytes exact

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

function sha256Hex(buf) {
  return createHash('sha256').update(buf).digest('hex');
}

function crc32Ieee(buf) {
  let crc = 0xffffffff;
  for (let i = 0; i < buf.length; i += 1) {
    crc ^= buf[i];
    for (let bit = 0; bit < 8; bit += 1) {
      const mask = -(crc & 1);
      crc = (crc >>> 1) ^ (0xedb88320 & mask);
    }
  }
  return (crc ^ 0xffffffff) >>> 0;
}

// ============================================================================
// Synthetic Media & Archive Builders (MKV EBML, MP4 ISO-BMFF, PKZIP, PE/MZ)
// ============================================================================

function ebmlVintSize(len) {
  if (len < 0x7f) {
    return Buffer.from([0x80 | len]);
  }
  if (len < 0x3fff) {
    const val = 0x4000 | len;
    return Buffer.from([(val >> 8) & 0xff, val & 0xff]);
  }
  if (len < 0x1fffff) {
    const val = 0x200000 | len;
    return Buffer.from([(val >> 16) & 0xff, (val >> 8) & 0xff, val & 0xff]);
  }
  const val = (0x10000000 | (len & 0x0fffffff)) >>> 0;
  const out = Buffer.alloc(4);
  out.writeUInt32BE(val, 0);
  return out;
}

function ebmlVint4(len) {
  const val = (0x10000000 | (len & 0x0fffffff)) >>> 0;
  const out = Buffer.alloc(4);
  out.writeUInt32BE(val, 0);
  return out;
}

function ebmlEl(idBytes, payloadBuf) {
  return Buffer.concat([Buffer.from(idBytes), ebmlVintSize(payloadBuf.length), payloadBuf]);
}

function ebmlEl4(idBytes, payloadBuf) {
  return Buffer.concat([Buffer.from(idBytes), ebmlVint4(payloadBuf.length), payloadBuf]);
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

function buildMkvHeaderAndTracks({
  videoCodecId = 'V_MPEGH/ISO/HEVC',
  width = 3840,
  height = 2160,
  hdr10 = true,
  audioLang = 'eng',
  subLangs = ['eng'],
} = {}) {
  const ebmlHeaderBody = Buffer.concat([
    ebmlUint([0x42, 0x86], 1),
    ebmlEl([0x42, 0x82], Buffer.from('matroska', 'ascii')),
  ]);
  const ebmlHeader = ebmlEl([0x1a, 0x45, 0xdf, 0xa3], ebmlHeaderBody);

  const videoParts = [ebmlUint([0xb0], width), ebmlUint([0xba], height)];
  if (hdr10) {
    const colour = ebmlUint([0x55, 0xba], 16);
    videoParts.push(ebmlEl([0x55, 0xb0], colour));
  }
  const videoEntry = ebmlEl(
    [0xae],
    Buffer.concat([
      ebmlUint([0x83], 1),
      ebmlEl([0x86], Buffer.from(videoCodecId, 'ascii')),
      ebmlEl([0xe0], Buffer.concat(videoParts)),
    ]),
  );

  const audioEntry = ebmlEl(
    [0xae],
    Buffer.concat([
      ebmlUint([0x83], 2),
      ebmlEl([0x86], Buffer.from('A_EAC3', 'ascii')),
      ebmlEl([0x22, 0xb5, 0x9c], Buffer.from(audioLang, 'ascii')),
      ebmlEl([0xe1], ebmlUint([0x9f], 6)),
    ]),
  );

  const subEntries = subLangs.map((lang) =>
    ebmlEl(
      [0xae],
      Buffer.concat([
        ebmlUint([0x83], 17),
        ebmlEl([0x86], Buffer.from('S_TEXT/UTF8', 'ascii')),
        ebmlEl([0x22, 0xb5, 0x9c], Buffer.from(lang, 'ascii')),
      ]),
    ),
  );

  const tracks = ebmlEl(
    [0x16, 0x54, 0xae, 0x6b],
    Buffer.concat([videoEntry, audioEntry, ...subEntries]),
  );
  return { ebmlHeader, tracks };
}

/**
 * Builds a binary-valid Matroska (`EBML`) container; if `exactTotalBytes` is set,
 * uses 4-byte EBML VINT sizes for Segment & Cluster so total file size equals `exactTotalBytes`.
 */
function buildSyntheticMkv({
  videoCodecId = 'V_MPEGH/ISO/HEVC',
  width = 3840,
  height = 2160,
  hdr10 = true,
  audioLang = 'eng',
  subLangs = ['eng'],
  clusterBytes = 32768,
  exactTotalBytes = null,
  seed = 0x5a,
} = {}) {
  const { ebmlHeader, tracks } = buildMkvHeaderAndTracks({
    videoCodecId,
    width,
    height,
    hdr10,
    audioLang,
    subLangs,
  });

  if (exactTotalBytes !== null) {
    // Overhead = ebmlHeader + segmentId(4) + segmentSize(4) + tracks + clusterId(4) + clusterSize(4)
    const overhead = ebmlHeader.length + 4 + 4 + tracks.length + 4 + 4;
    assert.ok(exactTotalBytes > overhead, 'exactTotalBytes must exceed EBML header overhead');
    const payloadLen = exactTotalBytes - overhead;
    const payload = Buffer.allocUnsafe(payloadLen);
    for (let i = 0; i < payloadLen; i += 1) {
      payload[i] = (Math.imul(i, 2654435761) ^ (i >>> 11) ^ seed) & 0xff;
    }
    const cluster = ebmlEl4([0x1f, 0x43, 0xb6, 0x75], payload);
    const segment = ebmlEl4([0x18, 0x53, 0x80, 0x67], Buffer.concat([tracks, cluster]));
    const full = Buffer.concat([ebmlHeader, segment]);
    assert.equal(full.length, exactTotalBytes, 'Exact MKV byte length mismatch');
    return full;
  }

  const payload = Buffer.allocUnsafe(clusterBytes);
  for (let i = 0; i < clusterBytes; i += 1) {
    payload[i] = (i * 31 + seed) & 0xff;
  }
  const cluster = ebmlEl([0x1f, 0x43, 0xb6, 0x75], payload);
  const segment = ebmlEl([0x18, 0x53, 0x80, 0x67], Buffer.concat([tracks, cluster]));
  return Buffer.concat([ebmlHeader, segment]);
}

function mp4Box(fourcc, payloadBuf) {
  const hdr = Buffer.alloc(8);
  hdr.writeUInt32BE(8 + payloadBuf.length, 0);
  hdr.write(fourcc, 4, 4, 'ascii');
  return Buffer.concat([hdr, payloadBuf]);
}

/**
 * Builds a binary-valid ISO-BMFF (`.mp4`) container with `1920x1080` `avc1` (`H.264`)
 * video track and `mp4a` (`AAC`) stereo English audio track.
 */
function buildSyntheticMp41080pAvc1({ mdatBytes = 8192 } = {}) {
  const ftyp = mp4Box('ftyp', Buffer.from('isom\x00\x00\x02\x00isomiso2mp41', 'binary'));

  // Video trak: 1920x1080 avc1
  const visualSample = Buffer.alloc(78, 0);
  visualSample.writeUInt16BE(1920, 24);
  visualSample.writeUInt16BE(1080, 26);
  const avc1 = mp4Box('avc1', visualSample);
  const vStsdBody = Buffer.concat([Buffer.from([0, 0, 0, 0, 0, 0, 0, 1]), avc1]);
  const vMinf = mp4Box('minf', mp4Box('stbl', mp4Box('stsd', vStsdBody)));
  const vHdlrBody = Buffer.alloc(25, 0);
  vHdlrBody.write('vide', 8, 4, 'ascii');
  const vTrak = mp4Box('trak', mp4Box('mdia', Buffer.concat([mp4Box('hdlr', vHdlrBody), vMinf])));

  // Audio trak: 2-channel mp4a (`eng` = 0x15c7 in packed 15-bit ISO-639-2/T)
  const mdhdBody = Buffer.alloc(24, 0);
  mdhdBody.writeUInt16BE(0x15c7, 20);
  const audioSample = Buffer.alloc(28, 0);
  audioSample.writeUInt16BE(2, 16);
  const mp4a = mp4Box('mp4a', audioSample);
  const aStsdBody = Buffer.concat([Buffer.from([0, 0, 0, 0, 0, 0, 0, 1]), mp4a]);
  const aMinf = mp4Box('minf', mp4Box('stbl', mp4Box('stsd', aStsdBody)));
  const aHdlrBody = Buffer.alloc(25, 0);
  aHdlrBody.write('soun', 8, 4, 'ascii');
  const aTrak = mp4Box(
    'trak',
    mp4Box('mdia', Buffer.concat([mp4Box('mdhd', mdhdBody), mp4Box('hdlr', aHdlrBody), aMinf])),
  );

  const moov = mp4Box('moov', Buffer.concat([vTrak, aTrak]));
  const mdatPayload = Buffer.alloc(mdatBytes, 0x42);
  const mdat = mp4Box('mdat', mdatPayload);
  return Buffer.concat([ftyp, moov, mdat]);
}

function buildSingleFileZip(entryName, contentBuf) {
  const nameBuf = Buffer.from(entryName, 'utf8');
  const compressed = zlib.deflateRawSync(contentBuf);
  const crc = crc32Ieee(contentBuf);

  const localHeader = Buffer.alloc(30 + nameBuf.length);
  localHeader.writeUInt32LE(0x04034b50, 0);
  localHeader.writeUInt16LE(20, 4);
  localHeader.writeUInt16LE(0x0800, 6);
  localHeader.writeUInt16LE(8, 8);
  localHeader.writeUInt16LE(0, 10);
  localHeader.writeUInt16LE(0, 12);
  localHeader.writeUInt32LE(crc, 14);
  localHeader.writeUInt32LE(compressed.length, 18);
  localHeader.writeUInt32LE(contentBuf.length, 22);
  localHeader.writeUInt16LE(nameBuf.length, 26);
  localHeader.writeUInt16LE(0, 28);
  nameBuf.copy(localHeader, 30);

  const centralOffset = localHeader.length + compressed.length;
  const centralHeader = Buffer.alloc(46 + nameBuf.length);
  centralHeader.writeUInt32LE(0x02014b50, 0);
  centralHeader.writeUInt16LE(20, 4);
  centralHeader.writeUInt16LE(20, 6);
  centralHeader.writeUInt16LE(0x0800, 8);
  centralHeader.writeUInt16LE(8, 10);
  centralHeader.writeUInt16LE(0, 12);
  centralHeader.writeUInt16LE(0, 14);
  centralHeader.writeUInt32LE(crc, 16);
  centralHeader.writeUInt32LE(compressed.length, 20);
  centralHeader.writeUInt32LE(contentBuf.length, 24);
  centralHeader.writeUInt16LE(nameBuf.length, 28);
  centralHeader.writeUInt16LE(0, 30);
  centralHeader.writeUInt16LE(0, 32);
  centralHeader.writeUInt16LE(0, 34);
  centralHeader.writeUInt16LE(0, 36);
  centralHeader.writeUInt32LE(0, 38);
  centralHeader.writeUInt32LE(0, 42);
  nameBuf.copy(centralHeader, 46);

  const eocd = Buffer.alloc(22);
  eocd.writeUInt32LE(0x06054b50, 0);
  eocd.writeUInt16LE(0, 4);
  eocd.writeUInt16LE(0, 6);
  eocd.writeUInt16LE(1, 8);
  eocd.writeUInt16LE(1, 10);
  eocd.writeUInt32LE(centralHeader.length, 12);
  eocd.writeUInt32LE(centralOffset, 16);
  eocd.writeUInt16LE(0, 20);

  return Buffer.concat([localHeader, compressed, centralHeader, eocd]);
}

// ============================================================================
// Binary & Static Directory Resolution + Process / FS Helpers
// ============================================================================

function resolveFlasharrBinary() {
  if (process.env.FLASHARR_BIN && process.env.FLASHARR_BIN.trim()) {
    const envBin = path.resolve(process.env.FLASHARR_BIN.trim());
    assert.ok(existsSync(envBin), `FLASHARR_BIN does not exist at ${envBin}`);
    return envBin;
  }
  const localDebugBin = path.join(REPO_ROOT, 'backend', 'target', 'debug', 'flasharr');
  if (existsSync(localDebugBin)) {
    return localDebugBin;
  }
  const localReleaseBin = path.join(REPO_ROOT, 'backend', 'target', 'release', 'flasharr');
  if (existsSync(localReleaseBin)) {
    return localReleaseBin;
  }
  console.log('[setup] Building flasharr binary via cargo build --bin flasharr ...');
  execFileSync(
    'cargo',
    [
      'build',
      '--manifest-path',
      path.join(REPO_ROOT, 'backend', 'Cargo.toml'),
      '--bin',
      'flasharr',
    ],
    { cwd: REPO_ROOT, stdio: 'inherit' },
  );
  assert.ok(existsSync(localDebugBin), `Expected compiled binary at ${localDebugBin}`);
  return localDebugBin;
}

function resolveStaticDir(tempRoot) {
  const builtFrontend = path.join(REPO_ROOT, 'frontend', 'build');
  if (existsSync(path.join(builtFrontend, 'index.html'))) {
    return builtFrontend;
  }
  const fallbackStatic = path.join(tempRoot, 'static');
  mkdirSync(fallbackStatic, { recursive: true });
  writeFileSync(
    path.join(fallbackStatic, 'index.html'),
    '<!doctype html><html><head><meta charset="utf-8"><title>Flasharr</title></head><body><div id="app">Flasharr SPA</div></body></html>',
    'utf8',
  );
  return fallbackStatic;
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

function findFilesRecursive(dir) {
  if (!existsSync(dir)) return [];
  const results = [];
  for (const entry of readdirSync(dir, { withFileTypes: true })) {
    const full = path.join(dir, entry.name);
    if (entry.isDirectory()) {
      results.push(...findFilesRecursive(full));
    } else if (entry.isFile()) {
      results.push(full);
    }
  }
  return results;
}

function readProcRssMiB(pid) {
  try {
    const raw = readFileSync(`/proc/${pid}/status`, 'utf8');
    const match = raw.match(/^VmRSS:\s+(\d+)\s+kB$/m);
    if (match) {
      return Number((Number(match[1]) / 1024).toFixed(2));
    }
  } catch {
    // Non-Linux fallback
  }
  return null;
}

function percentile(sortedAsc, p) {
  if (sortedAsc.length === 0) return 0;
  const idx = Math.min(sortedAsc.length - 1, Math.ceil((p / 100) * sortedAsc.length) - 1);
  return sortedAsc[Math.max(0, idx)];
}

// ============================================================================
// SQLite Fshare Catalog Seeder (for Scenario 3 Multi-Source Search)
// ============================================================================

function seedFshareCatalogItems(dbPath) {
  const now = Date.now();
  const items = [
    {
      sourceId: 'VIET4KVIP001',
      itemId: 'MAIVIP4KDV2024',
      name: 'Mai.2024.2160p.WEB-DL.DV.VietDub.HEVC.mkv',
      url: 'https://www.fshare.vn/file/MAIVIP4KDV2024',
      size: 18_253_611_008,
      year: 2024,
    },
    {
      sourceId: 'VIET4KVIP001',
      itemId: 'MAI1080PFSH2024',
      name: 'Mai.2024.1080p.WEB-DL.H264.mkv',
      url: 'https://www.fshare.vn/file/MAI1080PFSH2024',
      size: 4_294_967_296,
      year: 2024,
    },
  ];

  const statements = ['PRAGMA busy_timeout = 5000;', 'BEGIN IMMEDIATE;'];
  for (const it of items) {
    const locatorJson = JSON.stringify({ kind: 'hosted_file', url: it.url }).replace(/'/g, "''");
    const safeName = it.name.replace(/'/g, "''");
    statements.push(
      `DELETE FROM catalog_fts WHERE item_key = '${it.sourceId}' || char(31) || '${it.itemId}';`,
      `INSERT OR REPLACE INTO catalog_items (source_id, source_item_id, name, locator_json, size_bytes, is_folder, media_kind, year, first_seen_at, updated_at) VALUES ('${it.sourceId}', '${it.itemId}', '${safeName}', '${locatorJson}', ${it.size}, 0, 'movie', ${it.year}, ${now}, ${now});`,
      `INSERT INTO catalog_fts (item_key, name) VALUES ('${it.sourceId}' || char(31) || '${it.itemId}', '${safeName}');`,
    );
  }
  statements.push('COMMIT;');
  execFileSync('sqlite3', [dbPath, statements.join('\n')], { stdio: 'pipe' });
}

// ============================================================================
// Mock Upstream Suite (`127.0.0.1:0`)
//   - Range-capable `206 Partial Content` 4 MiB MKV host + fast 128 KiB host
//   - Throttled slow-drip Range host for Pause / Resume / Cancel / Delete
//   - Torznab XML indexer (`?t=caps`, `?t=movie`, `?t=search`)
//   - YTS v2 JSON mirror (`/api/v2/list_movies.json`)
//   - Legacy Radarr v3 (`/radarr/api/v3/*`) & Sonarr v3 (`/sonarr/api/v3/*`)
//   - Subdl, OpenSubtitles & Podnapisi `.zip` Vietnamese UTF-8 subtitle hosts
//   - Jellyfin & Emby media servers (`/System/Info`, `/Library/Media/Updated`)
// ============================================================================

async function startMockUpstreamSuite({ fourMibMkvBytes, fastImportMkvBytes }) {
  const viSrtBytes = Buffer.from(
    `\uFEFF1\r\n00:00:01,000 --> 00:00:05,000\r\n${VIET_SRT_LINE}\r\n`,
    'utf8',
  );
  const enSrtBytes = Buffer.from(
    '1\n00:00:01,000 --> 00:00:05,000\nEnglish reference subtitle line.\n',
    'utf8',
  );
  const viZipBytes = buildSingleFileZip('Movie.vi.srt', viSrtBytes);
  const enZipBytes = buildSingleFileZip('Movie.en.srt', enSrtBytes);

  const tomorrowIso = new Date(Date.now() + 2 * 86400 * 1000).toISOString().slice(0, 10);
  const inFourDaysIso = new Date(Date.now() + 4 * 86400 * 1000).toISOString().slice(0, 10);

  const stats = {
    fourMibHeadHits: 0,
    fourMibRangeRequests: [],
    activeFourMibRanges: 0,
    peakConcurrentFourMibRanges: 0,
    slowStreamRangeHits: 0,
    slowStreamAborts: 0,
    torznabCapsHits: 0,
    torznabSearchHits: 0,
    ytsHits: 0,
    radarrHits: 0,
    sonarrHits: 0,
    subdlSearches: [],
    viZipDownloads: 0,
    enZipDownloads: 0,
    opensubHits: 0,
    podnapisiHits: 0,
    jellyfinInfoHits: 0,
    jellyfinUpdates: [],
    embyInfoHits: 0,
    embyUpdates: [],
  };

  const sendJson = (res, status, payload) => {
    const body = Buffer.from(JSON.stringify(payload), 'utf8');
    res.writeHead(status, {
      'Content-Type': 'application/json; charset=utf-8',
      'Content-Length': String(body.length),
    });
    res.end(body);
  };

  const readBody = (req) =>
    new Promise((resolve, reject) => {
      const chunks = [];
      req.on('data', (c) => chunks.push(c));
      req.on('end', () => resolve(Buffer.concat(chunks).toString('utf8')));
      req.on('error', reject);
    });

  const serveRangeBuffer = (req, res, payloadBuf, filename, trackFourMib = false) => {
    const total = payloadBuf.length;
    const baseHeaders = {
      'Content-Type': 'video/x-matroska',
      'Accept-Ranges': 'bytes',
      ETag: `"v3-${total}"`,
      'Content-Disposition': `attachment; filename="${filename}"`,
    };
    if (req.method === 'HEAD') {
      if (trackFourMib) stats.fourMibHeadHits += 1;
      res.writeHead(200, { ...baseHeaders, 'Content-Length': String(total) });
      res.end();
      return;
    }
    const rangeHeader = req.headers.range;
    if (req.method === 'GET' && rangeHeader && /^bytes=\d+-\d*$/.test(rangeHeader)) {
      const [startRaw, endRaw] = rangeHeader.replace('bytes=', '').split('-');
      const start = Number(startRaw);
      const end = endRaw ? Math.min(Number(endRaw), total - 1) : total - 1;
      if (start >= total || start > end) {
        res.writeHead(416, { 'Content-Range': `bytes */${total}` });
        res.end();
        return;
      }
      const slice = payloadBuf.subarray(start, end + 1);
      if (trackFourMib) {
        // Ignore the 1-byte resolver probe (`bytes=0-0`) when counting real engine segment transfers,
        // or record both with explicit byte length so assertions verify real multi-segment transfers!
        stats.fourMibRangeRequests.push({ start, end, length: slice.length });
        if (slice.length > 1) {
          stats.activeFourMibRanges += 1;
          if (stats.activeFourMibRanges > stats.peakConcurrentFourMibRanges) {
            stats.peakConcurrentFourMibRanges = stats.activeFourMibRanges;
          }
        }
      }
      res.writeHead(206, {
        ...baseHeaders,
        'Content-Range': `bytes ${start}-${end}/${total}`,
        'Content-Length': String(slice.length),
      });
      // Stream in 4 chunks spaced 180 ms apart (~540 ms total) so all 4 segment workers
      // overlap concurrently AND span across >= 2 WebSocket 500ms ticks (emitting live
      // `downloading` progress frames followed by `completed`).
      if (trackFourMib && slice.length > 65536) {
        const chunkBytes = Math.ceil(slice.length / 4);
        let offset = 0;
        const step = () => {
          if (res.destroyed || res.writableEnded) {
            stats.activeFourMibRanges = Math.max(0, stats.activeFourMibRanges - 1);
            return;
          }
          const next = Math.min(offset + chunkBytes, slice.length);
          const part = slice.subarray(offset, next);
          offset = next;
          if (offset >= slice.length) {
            res.end(part, () => {
              stats.activeFourMibRanges = Math.max(0, stats.activeFourMibRanges - 1);
            });
          } else {
            res.write(part);
            setTimeout(step, 180);
          }
        };
        step();
        return;
      }
      res.end(slice, () => {
        if (trackFourMib && slice.length > 1) {
          stats.activeFourMibRanges = Math.max(0, stats.activeFourMibRanges - 1);
        }
      });
      return;
    }
    res.writeHead(200, { ...baseHeaders, 'Content-Length': String(total) });
    res.end(payloadBuf);
  };

  const server = http.createServer(async (req, res) => {
    try {
      const hostHdr = req.headers.host ?? '127.0.0.1';
      const parsed = new URL(req.url ?? '/', `http://${hostHdr}`);
      const pathname = parsed.pathname;

      // ---- 1) 4 MiB Range-capable 206 Partial Content Video Host -----------
      if (pathname === '/media/Arrival.2016.2160p.WEB-DL.HEVC.mkv') {
        serveRangeBuffer(req, res, fourMibMkvBytes, 'Arrival.2016.2160p.WEB-DL.HEVC.mkv', true);
        return;
      }

      // Fast Range video for PostImportHook -> Jellyfin + Emby notification check
      if (pathname === '/media/Furiosa.2024.2160p.WEB-DL.HEVC.mkv') {
        serveRangeBuffer(
          req,
          res,
          fastImportMkvBytes,
          'Furiosa.2024.2160p.WEB-DL.HEVC.mkv',
          false,
        );
        return;
      }

      // ---- 2) Throttled Slow Download Endpoint (for Pause/Cancel/Delete) ---
      if (pathname === '/media/Slow.Stream.2025.1080p.WEB-DL.mkv') {
        const total = FOUR_MIB;
        const baseHeaders = {
          'Content-Type': 'video/x-matroska',
          'Accept-Ranges': 'bytes',
          ETag: '"v3-slow-4mib"',
          'Content-Disposition': 'attachment; filename="Slow.Stream.2025.1080p.WEB-DL.mkv"',
        };
        if (req.method === 'HEAD') {
          res.writeHead(200, { ...baseHeaders, 'Content-Length': String(total) });
          res.end();
          return;
        }
        const rangeHeader = req.headers.range;
        let start = 0;
        let end = total - 1;
        let status = 200;
        if (rangeHeader && /^bytes=\d+-\d*$/.test(rangeHeader)) {
          const [sRaw, eRaw] = rangeHeader.replace('bytes=', '').split('-');
          start = Number(sRaw);
          end = eRaw ? Math.min(Number(eRaw), total - 1) : total - 1;
          status = 206;
        }
        const slice = fourMibMkvBytes.subarray(start, end + 1);
        if (slice.length === 1) {
          res.writeHead(status, {
            ...baseHeaders,
            ...(status === 206 ? { 'Content-Range': `bytes ${start}-${end}/${total}` } : {}),
            'Content-Length': '1',
          });
          res.end(slice);
          return;
        }
        stats.slowStreamRangeHits += 1;
        res.writeHead(status, {
          ...baseHeaders,
          ...(status === 206 ? { 'Content-Range': `bytes ${start}-${end}/${total}` } : {}),
          'Content-Length': String(slice.length),
        });
        let offset = 0;
        const chunkBytes = 16 * 1024;
        const timer = setInterval(() => {
          if (res.destroyed || res.writableEnded) {
            clearInterval(timer);
            return;
          }
          const nextEnd = Math.min(offset + chunkBytes, slice.length);
          res.write(slice.subarray(offset, nextEnd));
          offset = nextEnd;
          if (offset >= slice.length) {
            clearInterval(timer);
            res.end();
          }
        }, 80);
        req.on('close', () => {
          clearInterval(timer);
          if (offset < slice.length) {
            stats.slowStreamAborts += 1;
          }
        });
        return;
      }

      // ---- 3) Mock Torznab XML Indexer & YTS JSON Mirror -------------------
      if (pathname === '/torznab/api' && req.method === 'GET') {
        const providedKey = req.headers['x-api-key'] ?? parsed.searchParams.get('apikey');
        if (providedKey !== TORZNAB_API_KEY) {
          res.writeHead(200, { 'Content-Type': 'application/xml; charset=utf-8' });
          res.end('<?xml version="1.0" encoding="UTF-8"?><error code="100" description="Incorrect user credentials"/>');
          return;
        }
        const action = parsed.searchParams.get('t') ?? '';
        if (action === 'caps') {
          stats.torznabCapsHits += 1;
          res.writeHead(200, { 'Content-Type': 'application/xml; charset=utf-8' });
          res.end(`<?xml version="1.0" encoding="UTF-8"?>
<caps>
  <server title="Flasharr v3 Mock Torznab" />
  <searching>
    <search available="yes" supportedParams="q" />
    <tv-search available="yes" supportedParams="q,season,ep,imdbid,tvdbid" />
    <movie-search available="yes" supportedParams="q,imdbid,tmdbid" />
  </searching>
  <categories>
    <category id="2000" name="Movies" />
    <category id="5000" name="TV" />
  </categories>
</caps>`);
          return;
        }
        stats.torznabSearchHits += 1;
        res.writeHead(200, { 'Content-Type': 'application/rss+xml; charset=utf-8' });
        res.end(`<?xml version="1.0" encoding="UTF-8"?>
<rss version="2.0" xmlns:torznab="http://torznab.com/schemas/2015/feed">
  <channel>
    <title>Flasharr v3 Torznab</title>
    <item>
      <title>Mai.2024.2160p.WEB-DL.DolbyVision.VietDub.HEVC-V3VIP</title>
      <guid>mai-2024-2160p-dv-vietdub</guid>
      <link>magnet:?xt=urn:btih:1111111111111111111111111111111111111111&amp;dn=Mai.2024.2160p</link>
      <size>17179869184</size>
      <enclosure url="magnet:?xt=urn:btih:1111111111111111111111111111111111111111" length="17179869184" type="application/x-bittorrent" />
      <torznab:attr name="infohash" value="1111111111111111111111111111111111111111" />
      <torznab:attr name="seeders" value="95" />
      <torznab:attr name="peers" value="110" />
    </item>
    <item>
      <title>Mai.2024.1080p.WEB-DL.AAC.H264-STD</title>
      <guid>mai-2024-1080p-std</guid>
      <link>magnet:?xt=urn:btih:2222222222222222222222222222222222222222&amp;dn=Mai.2024.1080p</link>
      <size>4294967296</size>
      <enclosure url="magnet:?xt=urn:btih:2222222222222222222222222222222222222222" length="4294967296" type="application/x-bittorrent" />
      <torznab:attr name="infohash" value="2222222222222222222222222222222222222222" />
      <torznab:attr name="seeders" value="40" />
      <torznab:attr name="peers" value="50" />
    </item>
  </channel>
</rss>`);
        return;
      }

      if (pathname === '/api/v2/list_movies.json' && req.method === 'GET') {
        stats.ytsHits += 1;
        sendJson(res, 200, {
          status: 'ok',
          status_message: 'Query was successful',
          data: {
            movie_count: 1,
            movies: [
              {
                id: 9901,
                imdb_code: 'tt30830167',
                title: 'Mai',
                title_english: 'Mai',
                year: 2024,
                torrents: [
                  {
                    hash: '3333333333333333333333333333333333333333',
                    quality: '1080p',
                    type: 'web',
                    video_codec: 'x264',
                    size: '2.4 GB',
                    size_bytes: 2576980377,
                    seeds: 64,
                    peers: 18,
                  },
                ],
              },
            ],
          },
        });
        return;
      }

      // ---- 4) Legacy Radarr v3 & Sonarr v3 Migration Servers ---------------
      if (pathname.startsWith('/radarr/api/v3/') || pathname.startsWith('/sonarr/api/v3/')) {
        const isRadarr = pathname.startsWith('/radarr/');
        const expectedKey = isRadarr ? RADARR_API_KEY : SONARR_API_KEY;
        const providedKey = req.headers['x-api-key'] ?? parsed.searchParams.get('apikey');
        if (providedKey !== expectedKey) {
          sendJson(res, 401, { message: 'Unauthorized' });
          return;
        }
        const subPath = pathname.replace(/^\/(radarr|sonarr)/, '');
        if (isRadarr) {
          stats.radarrHits += 1;
          if (subPath === '/api/v3/system/status') {
            sendJson(res, 200, { appName: 'Radarr', version: '5.14.0.9383' });
            return;
          }
          if (subPath === '/api/v3/rootfolder') {
            sendJson(res, 200, [{ id: 1, path: '/old/movies', accessible: true, freeSpace: 500000000000 }]);
            return;
          }
          if (subPath === '/api/v3/qualityprofile') {
            sendJson(res, 200, [
              {
                id: 10,
                name: 'Cinephile 4K Remux',
                upgradeAllowed: true,
                cutoff: 18,
                items: [
                  {
                    quality: { id: 7, name: 'Bluray-1080p', source: 'bluray', resolution: 1080 },
                    items: [],
                    allowed: true,
                  },
                  {
                    quality: { id: 18, name: 'WEBDL-2160p', source: 'webdl', resolution: 2160 },
                    items: [],
                    allowed: true,
                  },
                ],
              },
            ]);
            return;
          }
          if (subPath === '/api/v3/tag') {
            sendJson(res, 200, [{ id: 1, label: 'viet-vip' }]);
            return;
          }
          if (subPath === '/api/v3/movie') {
            sendJson(res, 200, [
              {
                id: 42,
                title: 'Dune: Part Two',
                year: 2024,
                tmdbId: 693134,
                imdbId: 'tt15239678',
                status: 'released',
                minimumAvailability: 'released',
                inCinemas: '2024-03-01',
                digitalRelease: '2024-04-16',
                monitored: true,
                hasFile: true,
                path: '/old/movies/Dune Part Two (2024)',
                rootFolderPath: '/old/movies',
                qualityProfileId: 10,
                tags: [1],
                sizeOnDisk: 65536,
                collection: {
                  tmdbId: 726871,
                  title: 'Dune Collection',
                },
                movieFile: {
                  id: 501,
                  relativePath: 'Dune.Part.Two.2024.1080p.BluRay.x264.mp4',
                  path: '/old/movies/Dune Part Two (2024)/Dune.Part.Two.2024.1080p.BluRay.x264.mp4',
                  size: 16384,
                  quality: {
                    quality: { id: 7, name: 'Bluray-1080p', source: 'bluray', resolution: 1080 },
                  },
                },
              },
              {
                id: 43,
                title: 'Furiosa: A Mad Max Saga',
                year: 2024,
                tmdbId: 786892,
                imdbId: 'tt12037194',
                status: 'released',
                minimumAvailability: 'released',
                inCinemas: '2024-05-24',
                digitalRelease: tomorrowIso,
                monitored: true,
                hasFile: false,
                path: '/old/movies/Furiosa A Mad Max Saga (2024)',
                rootFolderPath: '/old/movies',
                qualityProfileId: 10,
                tags: [1],
                sizeOnDisk: 0,
              },
            ]);
            return;
          }
        } else {
          stats.sonarrHits += 1;
          if (subPath === '/api/v3/system/status') {
            sendJson(res, 200, { appName: 'Sonarr', version: '4.0.10.2544' });
            return;
          }
          if (subPath === '/api/v3/rootfolder') {
            sendJson(res, 200, [{ id: 1, path: '/old/tv', accessible: true, freeSpace: 500000000000 }]);
            return;
          }
          if (subPath === '/api/v3/qualityprofile') {
            sendJson(res, 200, [
              {
                id: 20,
                name: 'HD Series 1080p',
                upgradeAllowed: true,
                cutoff: 3,
                items: [
                  {
                    quality: { id: 3, name: 'WEBDL-1080p', source: 'webdl', resolution: 1080 },
                    items: [],
                    allowed: true,
                  },
                ],
              },
            ]);
            return;
          }
          if (subPath === '/api/v3/tag') {
            sendJson(res, 200, [{ id: 10, label: 'vietsub' }]);
            return;
          }
          if (subPath === '/api/v3/series') {
            sendJson(res, 200, [
              {
                id: 101,
                title: 'Shogun',
                year: 2024,
                tvdbId: 392256,
                tmdbId: 126308,
                imdbId: 'tt2788316',
                seriesType: 'standard',
                status: 'continuing',
                monitored: true,
                seasonFolder: true,
                path: '/old/tv/Shogun (2024)',
                rootFolderPath: '/old/tv',
                qualityProfileId: 20,
                tags: [10],
                seasons: [
                  { seasonNumber: 1, monitored: true },
                  { seasonNumber: 2, monitored: true },
                ],
              },
            ]);
            return;
          }
          if (subPath === '/api/v3/episode') {
            sendJson(res, 200, [
              {
                id: 1001,
                seriesId: 101,
                seasonNumber: 1,
                episodeNumber: 1,
                title: 'Anjin',
                airDate: '2024-02-27',
                airDateUtc: '2024-02-27T04:00:00Z',
                monitored: true,
                hasFile: true,
                episodeFileId: 7001,
              },
              {
                id: 1002,
                seriesId: 101,
                seasonNumber: 1,
                episodeNumber: 2,
                title: 'Servants of Two Masters',
                airDate: tomorrowIso,
                airDateUtc: `${tomorrowIso}T04:00:00Z`,
                monitored: true,
                hasFile: false,
              },
              {
                id: 2001,
                seriesId: 101,
                seasonNumber: 2,
                episodeNumber: 1,
                title: 'Edo Dawn',
                airDate: inFourDaysIso,
                airDateUtc: `${inFourDaysIso}T04:00:00Z`,
                monitored: true,
                hasFile: false,
              },
            ]);
            return;
          }
          if (subPath === '/api/v3/episodefile') {
            sendJson(res, 200, [
              {
                id: 7001,
                seriesId: 101,
                seasonNumber: 1,
                relativePath: 'Season 01/Shogun.2024.S01E01.1080p.WEB-DL.mkv',
                path: '/old/tv/Shogun (2024)/Season 01/Shogun.2024.S01E01.1080p.WEB-DL.mkv',
                size: 32768,
                quality: {
                  quality: { id: 3, name: 'WEBDL-1080p', source: 'webdl', resolution: 1080 },
                },
              },
            ]);
            return;
          }
        }
      }

      // ---- 5) Subtitle Providers (Subdl, OpenSubtitles, Podnapisi) ---------
      if (pathname === '/api/v1/infos/formats' && req.method === 'GET') {
        if (req.headers['api-key'] !== OPENSUB_API_KEY) {
          sendJson(res, 401, { message: 'Invalid OpenSubtitles API key' });
          return;
        }
        stats.opensubHits += 1;
        sendJson(res, 200, { data: { output_formats: ['srt', 'vtt'] } });
        return;
      }

      if (pathname === '/api/v1/subtitles' && req.method === 'GET') {
        // Distinguish OpenSubtitles (`Api-Key` header) vs Subdl (`?api_key=` query)
        if (req.headers['api-key']) {
          if (req.headers['api-key'] !== OPENSUB_API_KEY) {
            sendJson(res, 401, { message: 'Unauthorized' });
            return;
          }
          stats.opensubHits += 1;
          sendJson(res, 200, { data: [] });
          return;
        }
        if (parsed.searchParams.get('api_key') !== SUBDL_API_KEY) {
          sendJson(res, 401, { status: false, error: 'Invalid Subdl API key' });
          return;
        }
        const langs = parsed.searchParams.get('languages') ?? '';
        const filmName = parsed.searchParams.get('film_name') ?? 'Movie';
        stats.subdlSearches.push({ langs, filmName });
        sendJson(res, 200, {
          status: true,
          subtitles: [
            {
              release_name: `${filmName}.2160p.WEB-DL.HEVC.srt`,
              lang: 'vietnamese',
              language: 'VI',
              url: '/subtitle/movie-vi.zip',
              hi: false,
              download_count: 2450,
            },
            {
              release_name: `${filmName}.2160p.WEB-DL.HEVC.srt`,
              lang: 'english',
              language: 'EN',
              url: '/subtitle/movie-en.zip',
              hi: false,
              download_count: 3100,
            },
          ],
        });
        return;
      }

      if (pathname === '/subtitle/movie-vi.zip' && req.method === 'GET') {
        stats.viZipDownloads += 1;
        res.writeHead(200, {
          'Content-Type': 'application/zip',
          'Content-Length': String(viZipBytes.length),
        });
        res.end(viZipBytes);
        return;
      }
      if (pathname === '/subtitle/movie-en.zip' && req.method === 'GET') {
        stats.enZipDownloads += 1;
        res.writeHead(200, {
          'Content-Type': 'application/zip',
          'Content-Length': String(enZipBytes.length),
        });
        res.end(enZipBytes);
        return;
      }
      if (pathname === '/subtitles/search/old' && req.method === 'GET') {
        stats.podnapisiHits += 1;
        res.writeHead(200, { 'Content-Type': 'application/xml; charset=utf-8' });
        res.end(`<?xml version="1.0" encoding="utf-8"?>
<results>
  <pagination><current>1</current><count>1</count><results>1</results></pagination>
  <subtitle>
    <pid>VI777</pid>
    <title>Parasite</title>
    <year>2019</year>
    <release>Parasite.2019.1080p.BluRay.x264</release>
    <languageId>45</languageId>
    <languageName>Vietnamese</languageName>
    <language>vi</language>
    <flags></flags>
    <downloads>1100</downloads>
  </subtitle>
</results>`);
        return;
      }
      if (pathname === '/subtitles/VI777/download' && req.method === 'GET') {
        stats.viZipDownloads += 1;
        res.writeHead(200, {
          'Content-Type': 'application/zip',
          'Content-Length': String(viZipBytes.length),
        });
        res.end(viZipBytes);
        return;
      }

      // ---- 6) Mock Jellyfin & Emby Media Servers ---------------------------
      if (pathname === '/System/Info' && req.method === 'GET') {
        const token = req.headers['x-emby-token'];
        if (req.headers.authorization === `MediaBrowser Token="${JELLYFIN_TOKEN}"`) {
          stats.jellyfinInfoHits += 1;
          sendJson(res, 200, {
            ServerName: 'Flasharr v3 Jellyfin',
            Version: '10.10.3',
            ProductName: 'Jellyfin Server',
            Id: 'jf-v3-node',
          });
          return;
        }
        if (token === EMBY_TOKEN) {
          stats.embyInfoHits += 1;
          sendJson(res, 200, {
            ServerName: 'Flasharr v3 Emby',
            Version: '4.8.10.0',
            ProductName: 'Emby Server',
            Id: 'emby-v3-node',
          });
          return;
        }
        sendJson(res, 401, { message: 'Invalid media server token' });
        return;
      }

      if (pathname === '/Library/Media/Updated' && req.method === 'POST') {
        const token = req.headers['x-emby-token'];
        const raw = await readBody(req);
        const body = raw ? JSON.parse(raw) : {};
        const updates = body.Updates ?? body.updates ?? [];
        if (req.headers.authorization === `MediaBrowser Token="${JELLYFIN_TOKEN}"`) {
          stats.jellyfinUpdates.push(...updates);
          res.writeHead(204);
          res.end();
          return;
        }
        if (token === EMBY_TOKEN) {
          stats.embyUpdates.push(...updates);
          res.writeHead(204);
          res.end();
          return;
        }
        sendJson(res, 401, { message: 'Invalid media server token' });
        return;
      }

      sendJson(res, 404, { error: `No mock route for ${req.method} ${pathname}` });
    } catch (err) {
      sendJson(res, 500, { error: String(err) });
    }
  });

  await new Promise((resolve, reject) => {
    server.once('error', reject);
    server.listen(0, '127.0.0.1', resolve);
  });

  const addr = server.address();
  const port = typeof addr === 'object' && addr ? addr.port : 0;
  return {
    port,
    baseUrl: `http://127.0.0.1:${port}`,
    stats,
    close: () => new Promise((resolve) => server.close(() => resolve())),
  };
}

// ============================================================================
// Authenticated HTTP & Multiplexed WebSocket Client Helpers
// ============================================================================

function createApiClient(baseUrl) {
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
      signal: AbortSignal.timeout(30000),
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
    };
  }

  return {
    request,
    authed: (method, routePath, opts = {}) =>
      request(method, routePath, {
        ...opts,
        headers: {
          ...(sessionCookie ? { Cookie: sessionCookie } : {}),
          ...(opts.headers ?? {}),
        },
      }),
    getCookie: () => sessionCookie,
  };
}

async function openWsSession(wsUrl, cookie) {
  const frames = [];
  const waiters = [];

  const notify = () => {
    for (let i = waiters.length - 1; i >= 0; i -= 1) {
      const w = waiters[i];
      const match = frames.find(w.predicate);
      if (match) {
        waiters.splice(i, 1);
        clearTimeout(w.timer);
        w.resolve(match);
      }
    }
  };

  const ws = new WebSocket(wsUrl, {
    headers: { Cookie: cookie },
  });

  await new Promise((resolve, reject) => {
    const timer = setTimeout(() => reject(new Error('WebSocket handshake timed out')), 10000);
    ws.addEventListener('open', () => {
      clearTimeout(timer);
      resolve();
    });
    ws.addEventListener('error', (ev) => {
      clearTimeout(timer);
      reject(new Error(`WebSocket connection error: ${ev.message ?? 'unknown'}`));
    });
  });

  ws.addEventListener('message', (ev) => {
    const frame = JSON.parse(String(ev.data));
    if (frame.type === 'ping') {
      ws.send(JSON.stringify({ type: 'pong' }));
      return;
    }
    frames.push(frame);
    notify();
  });

  const waitForFrame = (predicate, label, timeoutMs = 15000) => {
    const existing = frames.find(predicate);
    if (existing) return Promise.resolve(existing);
    return new Promise((resolve, reject) => {
      const timer = setTimeout(() => {
        reject(
          new Error(
            `Timed out waiting for WS frame (${label}) after ${timeoutMs}ms. Frames seen (${frames.length}): ${JSON.stringify(frames.slice(-10))}`,
          ),
        );
      }, timeoutMs);
      waiters.push({ predicate, resolve, timer });
    });
  };

  return {
    ws,
    frames,
    send: (msg) => ws.send(JSON.stringify(msg)),
    waitForFrame,
    close: () => ws.close(),
  };
}

async function waitForServerReady(baseUrl, childState, timeoutMs = 25000) {
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    if (childState.exited) {
      throw new Error(
        `flasharr exited prematurely (code=${childState.code}, signal=${childState.signal}):\n${childState.logs.join('')}`,
      );
    }
    try {
      const res = await fetch(`${baseUrl}/api/health`, {
        signal: AbortSignal.timeout(1500),
      });
      if (res.status === 200) return;
    } catch {
      // Waiting for TCP bind & SQLite migrations
    }
    await sleep(100);
  }
  throw new Error(`Timed out waiting for ${baseUrl}/api/health:\n${childState.logs.join('')}`);
}

// ============================================================================
// Main 10-Scenario Deep E2E Evaluation Runner
// ============================================================================

async function main() {
  const suiteStarted = performance.now();
  const flasharrBin = resolveFlasharrBinary();
  const tempRoot = mkdtempSync(path.join(os.tmpdir(), 'flasharr-v3-api-eval-'));
  const dataDir = path.join(tempRoot, 'data');
  const downloadsDir = path.join(tempRoot, 'downloads');
  const moviesDir = path.join(tempRoot, 'movies');
  const tvDir = path.join(tempRoot, 'tv');
  for (const dir of [dataDir, downloadsDir, moviesDir, tvDir]) {
    mkdirSync(dir, { recursive: true });
  }
  const staticDir = resolveStaticDir(tempRoot);

  // Build deterministic 4 MiB 2160p HEVC MKV payload and compute expected SHA-256 upfront.
  const fourMibMkvBytes = buildSyntheticMkv({
    videoCodecId: 'V_MPEGH/ISO/HEVC',
    width: 3840,
    height: 2160,
    hdr10: true,
    audioLang: 'eng',
    subLangs: ['eng'],
    exactTotalBytes: FOUR_MIB,
    seed: 0xa5,
  });
  assert.equal(fourMibMkvBytes.length, FOUR_MIB);
  const expectedFourMibSha256 = sha256Hex(fourMibMkvBytes);

  const fastImportMkvBytes = buildSyntheticMkv({
    videoCodecId: 'V_MPEGH/ISO/HEVC',
    width: 3840,
    height: 2160,
    hdr10: true,
    audioLang: 'eng',
    subLangs: ['eng'],
    clusterBytes: 131072,
    seed: 0x3c,
  });
  const expectedFastImportSha256 = sha256Hex(fastImportMkvBytes);

  const mock = await startMockUpstreamSuite({ fourMibMkvBytes, fastImportMkvBytes });
  const port = await findFreePort();
  const baseUrl = `http://127.0.0.1:${port}`;
  const wsUrl = `ws://127.0.0.1:${port}/api/ws`;

  const childState = { exited: false, code: null, signal: null, logs: [] };
  const spawnStarted = performance.now();
  const serverProc = spawn(flasharrBin, [], {
    cwd: REPO_ROOT,
    env: {
      ...process.env,
      FLASHARR_PORT: String(port),
      FLASHARR_APPDATA_DIR: dataDir,
      FLASHARR_STATIC_DIR: staticDir,
      FLASHARR_AUTH_MODE: 'hybrid',
      FLASHARR_PROXY_USER_HEADER: 'Remote-User',
      FLASHARR_TRUSTED_PROXIES: '127.0.0.1/32,::1/128',
      FLASHARR_COOKIE_SECURE: 'false',
      RUST_LOG: process.env.RUST_LOG ?? 'info',
    },
    stdio: ['ignore', 'pipe', 'pipe'],
  });

  const pushLog = (chunk) => {
    childState.logs.push(chunk.toString('utf8'));
    if (childState.logs.length > 250) childState.logs.shift();
  };
  serverProc.stdout.on('data', pushLog);
  serverProc.stderr.on('data', pushLog);
  serverProc.on('exit', (code, signal) => {
    childState.exited = true;
    childState.code = code;
    childState.signal = signal;
  });

  const scenarioTimings = [];
  const runScenario = async (num, title, fn) => {
    const t0 = performance.now();
    try {
      const detail = await fn();
      const ms = Number((performance.now() - t0).toFixed(1));
      scenarioTimings.push({ num, title, ms, ok: true, detail });
      console.log(`PASS [${num}/10] ${title} (${ms} ms)${detail ? ` — ${detail}` : ''}`);
    } catch (err) {
      const ms = Number((performance.now() - t0).toFixed(1));
      scenarioTimings.push({ num, title, ms, ok: false });
      console.error(`FAIL [${num}/10] ${title} (${ms} ms):\n${err?.stack ?? err}`);
      throw err;
    }
  };

  try {
    await waitForServerReady(baseUrl, childState);
    const coldBootMs = Number((performance.now() - spawnStarted).toFixed(1));
    console.log(`[setup] Binary: ${flasharrBin}`);
    console.log(`[setup] Flasharr ready at ${baseUrl} in ${coldBootMs} ms (mock=${mock.baseUrl})`);
    console.log(`[setup] 4 MiB MKV SHA-256: ${expectedFourMibSha256}`);

    const api = createApiClient(baseUrl);

    // Bootstrap first-run admin account, download settings (4 segments/file), and library roots.
    const setupRes = await api.request('POST', '/api/setup', {
      body: { username: ADMIN_USER, password: ADMIN_PASS },
      captureCookie: true,
    });
    assert.equal(setupRes.status, 200, `POST /api/setup failed: ${setupRes.rawText}`);
    const adminApiKey = setupRes.json?.api_key ?? '';
    assert.ok(adminApiKey.length >= 16, 'Expected generated admin API key');

    const dlCfg = await api.authed('PUT', '/api/settings/downloads', {
      body: {
        download_root: downloadsDir,
        max_concurrent: 3,
        speed_limit_kib: null,
        segments_per_file: 4,
        max_reassign_kib: 512,
        auto_speed_up: false,
      },
    });
    assert.equal(dlCfg.status, 200, `PUT /api/settings/downloads: ${dlCfg.rawText}`);

    const libCfg = await api.authed('PUT', '/api/settings/library', {
      body: {
        movies_root: moviesDir,
        series_root: tvDir,
        link_kind: 'hardlink',
        symlink_real_base: null,
      },
    });
    assert.equal(libCfg.status, 200, `PUT /api/settings/library: ${libCfg.rawText}`);
    await sleep(100);

    // Register local `http_host` plugin instance explicitly allowing `127.0.0.1` so
    // local mock upstream Range downloads pass `net_guard` rule S3 while unconfigured
    // loopback/private hosts (`[::1]`, `10.0.0.1`) remain strictly blocked!
    const localHttpInst = await api.authed('POST', '/api/plugin-instances', {
      body: {
        plugin: 'http_host',
        name: 'Local E2E Range Host',
        enabled: true,
        settings: {
          allowed_hosts: '127.0.0.1',
        },
        secrets: {},
      },
    });
    assert.equal(localHttpInst.status, 201, `Create http_host instance: ${localHttpInst.rawText}`);

    // Shared IDs across scenarios
    let mkvFileId = 0;
    let mp4FileId = 0;
    let matrixMovieId = 0;
    let shogunSeriesId = 0;
    let jellyfinInstanceId = '';
    let embyInstanceId = '';
    let stressMetrics = null;

    // ------------------------------------------------------------------------
    // Scenario 1: Multi-Segment HTTP Range Download (4 MiB) + Byte-Exact
    //             SHA-256 + `/api/ws` Monotonic Seq & `after=<seq>` Replay
    // ------------------------------------------------------------------------
    await runScenario(
      1,
      'Multi-Segment 4 MiB HTTP Range Download + SHA-256 + /api/ws after=<seq> Replay',
      async () => {
        const ws1 = await openWsSession(wsUrl, api.getCookie());
        try {
          ws1.send({ type: 'subscribe', topic: 'acquisition' });
          const subAck = await ws1.waitForFrame(
            (f) => f.type === 'subscribed' && f.topic === 'acquisition',
            'subscribed:acquisition',
          );
          const initialSeq = subAck.latest;

          // Submit 4 MiB direct HTTP acquisition against Range-capable 206 host.
          const createRes = await api.authed('POST', '/api/acquisitions', {
            body: {
              url: `${mock.baseUrl}/media/Arrival.2016.2160p.WEB-DL.HEVC.mkv`,
            },
          });
          assert.equal(createRes.status, 201, `POST /api/acquisitions: ${createRes.rawText}`);
          const acqId = createRes.json?.id;
          assert.ok(acqId, 'Expected acquisition id');

          // Wait for acquisition terminal state (`completed` or `failed`) over live `/api/ws`.
          await ws1.waitForFrame(
            (f) =>
              f.type === 'events' &&
              f.topic === 'acquisition' &&
              f.items.some(
                (it) =>
                  it.event?.kind === 'acquisition_changed' &&
                  it.event?.id === acqId &&
                  ['completed', 'failed'].includes(it.event?.state),
              ),
            `acquisition:${acqId}:terminal`,
            20000,
          );

          const detailRes = await api.authed('GET', `/api/acquisitions/${acqId}`);
          assert.equal(detailRes.status, 200);
          assert.equal(
            detailRes.json?.state,
            'completed',
            `Expected 4 MiB Range acquisition to complete, got: ${detailRes.rawText}`,
          );

          // Verify >= 2 multi-segment HTTP 206 Range requests hit the mock upstream!
          const segmentRanges = mock.stats.fourMibRangeRequests.filter((r) => r.length > 1);
          assert.ok(
            segmentRanges.length >= 2,
            `Expected >= 2 multi-segment Range requests, got ${segmentRanges.length}: ${JSON.stringify(mock.stats.fourMibRangeRequests)}`,
          );

          // Verify monotonic `seq` ordering across all `/api/ws` `acquisition` frames.
          const eventItems = ws1.frames
            .filter((f) => f.type === 'events' && f.topic === 'acquisition')
            .flatMap((f) => {
              const maxInFrame = Math.max(...f.items.map((i) => i.seq));
              assert.ok(f.latest >= maxInFrame, 'frame.latest must be >= max item seq');
              return f.items;
            });
          assert.ok(eventItems.length >= 2, 'Expected >= 2 sequenced WS events');
          for (let i = 1; i < eventItems.length; i += 1) {
            assert.ok(
              eventItems[i].seq > eventItems[i - 1].seq,
              `Non-monotonic WS seq: ${eventItems[i - 1].seq} -> ${eventItems[i].seq}`,
            );
          }

          // Verify downloaded 4 MiB file on disk matches expected SHA-256 100%!
          const downloadedFiles = findFilesRecursive(downloadsDir).filter((p) =>
            p.endsWith('Arrival.2016.2160p.WEB-DL.HEVC.mkv'),
          );
          assert.equal(
            downloadedFiles.length,
            1,
            `Expected downloaded Arrival MKV in ${downloadsDir}, found: ${JSON.stringify(downloadedFiles)}`,
          );
          const diskBytes = readFileSync(downloadedFiles[0]);
          assert.equal(diskBytes.length, FOUR_MIB, 'Downloaded file must be exact 4 MiB');
          const actualSha256 = sha256Hex(diskBytes);
          assert.equal(
            actualSha256,
            expectedFourMibSha256,
            'Downloaded 4 MiB MKV SHA-256 mismatch!',
          );

          // Verify WebSocket reconnect delta replay with `after=<seq>`:
          // Subscribe from `eventItems[0].seq` (the in-flight progress seq!) on a fresh socket
          // and verify replayed delta frames carry strictly `seq > midSeq` up to `latestSeq`!
          const latestSeq = eventItems.at(-1).seq;
          const midSeq = eventItems[0].seq;
          assert.ok(midSeq > initialSeq && latestSeq > midSeq, 'Expected distinct midSeq < latestSeq');
          const ws2 = await openWsSession(wsUrl, api.getCookie());
          try {
            ws2.send({ type: 'subscribe', topic: 'acquisition', after: midSeq });
            const sub2 = await ws2.waitForFrame(
              (f) => f.type === 'subscribed' && f.topic === 'acquisition',
              'ws2:subscribed:after',
            );
            assert.ok(sub2.latest >= latestSeq);
            const replayFrame = await ws2.waitForFrame(
              (f) => f.type === 'events' && f.topic === 'acquisition',
              'ws2:delta-replay',
            );
            assert.ok(replayFrame.items.length >= 1, 'Expected delta replay items');
            assert.ok(
              replayFrame.items.every((it) => it.seq > midSeq),
              `Delta replay leaked seq <= ${midSeq}: ${JSON.stringify(replayFrame.items)}`,
            );
          } finally {
            ws2.close();
          }

          return `${segmentRanges.length} Range segments (peak=${mock.stats.peakConcurrentFourMibRanges}), SHA-256=${actualSha256.slice(0, 16)}…, WS seq ${eventItems[0].seq}..${latestSeq} + after=${midSeq} replay verified`;
        } finally {
          ws1.close();
        }
      },
    );

    // ------------------------------------------------------------------------
    // Scenario 2: Slow Stream Pause, Resume, Cancel & Clean Delete Lifecycle
    // ------------------------------------------------------------------------
    await runScenario(
      2,
      'Throttled HTTP Acquisition Pause, Resume, Cancel & Delete Lifecycle',
      async () => {
        const ws = await openWsSession(wsUrl, api.getCookie());
        try {
          ws.send({ type: 'subscribe', topic: 'acquisition' });
          await ws.waitForFrame(
            (f) => f.type === 'subscribed' && f.topic === 'acquisition',
            'subscribed:acquisition:slow',
          );

          const slowCreate = await api.authed('POST', '/api/acquisitions', {
            body: {
              url: `${mock.baseUrl}/media/Slow.Stream.2025.1080p.WEB-DL.mkv`,
            },
          });
          assert.equal(slowCreate.status, 201, `Slow POST /api/acquisitions: ${slowCreate.rawText}`);
          const slowId = slowCreate.json.id;

          // Wait until transfer enters `downloading` state and streams active bytes.
          let sawDownloading = false;
          for (let i = 0; i < 40; i += 1) {
            const cur = await api.authed('GET', `/api/acquisitions/${slowId}`);
            if (cur.status === 200 && cur.json?.state === 'downloading') {
              sawDownloading = true;
              break;
            }
            await sleep(75);
          }
          assert.ok(sawDownloading, 'Slow stream must enter active downloading state');

          // Pause -> verify state === 'paused'
          const pauseRes = await api.authed('POST', `/api/acquisitions/${slowId}/pause`);
          assert.equal(pauseRes.status, 200, `Pause failed: ${pauseRes.rawText}`);
          assert.equal(pauseRes.json?.state, 'paused');

          // Resume -> verify state transitions back out of paused
          const resumeRes = await api.authed('POST', `/api/acquisitions/${slowId}/resume`);
          assert.equal(resumeRes.status, 200, `Resume failed: ${resumeRes.rawText}`);
          assert.ok(['queued', 'resolving', 'downloading'].includes(resumeRes.json?.state));
          await sleep(150);

          // Cancel -> verify state === 'cancelled'
          const cancelRes = await api.authed('POST', `/api/acquisitions/${slowId}/cancel`);
          assert.equal(cancelRes.status, 200, `Cancel failed: ${cancelRes.rawText}`);
          assert.equal(cancelRes.json?.state, 'cancelled');

          // Delete -> verify 204, WS `acquisition_removed`, and 404 on subsequent GET
          const delRes = await api.authed('DELETE', `/api/acquisitions/${slowId}`);
          assert.equal(delRes.status, 204, `Delete failed: ${delRes.rawText}`);

          await ws.waitForFrame(
            (f) =>
              f.type === 'events' &&
              f.topic === 'acquisition' &&
              f.items.some(
                (it) => it.event?.kind === 'acquisition_removed' && it.event?.id === slowId,
              ),
            'acquisition_removed:slow',
          );

          const afterGet = await api.authed('GET', `/api/acquisitions/${slowId}`);
          assert.equal(afterGet.status, 404, 'Deleted acquisition must return 404');

          // Also verify zero-config strict SSRF guard STILL blocks unallowed `[::1]` loopback!
          const ssrfAcq = await api.authed('POST', '/api/acquisitions', {
            body: { url: `http://[::1]:${mock.port}/media/Arrival.2016.2160p.WEB-DL.HEVC.mkv` },
          });
          assert.equal(ssrfAcq.status, 201);
          let ssrfBlocked = false;
          for (let i = 0; i < 25; i += 1) {
            const check = await api.authed('GET', `/api/acquisitions/${ssrfAcq.json.id}`);
            if (check.json?.state === 'failed') {
              ssrfBlocked = true;
              break;
            }
            await sleep(80);
          }
          assert.ok(ssrfBlocked, 'Unallowed [::1] loopback host must still be blocked by net_guard');
          await api.authed('DELETE', `/api/acquisitions/${ssrfAcq.json.id}`);

          return `pause->resume->cancel->delete(204) verified (${mock.stats.slowStreamAborts} stream abort(s)); unallowed [::1] SSRF blocked`;
        } finally {
          ws.close();
        }
      },
    );

    // ------------------------------------------------------------------------
    // Scenario 3: Progressive Multi-Source Search Engine (`POST /api/searches`
    //             + `/api/ws` `search:<id>` + Vietnamese 4K DV VietDub Ranking)
    // ------------------------------------------------------------------------
    await runScenario(
      3,
      'Progressive Multi-Source Search (Fshare Catalog + Torznab + YTS) & VietDub 4K DV Ranking',
      async () => {
        // 1) Import Fshare VIP folder sources + verify GET /api/catalog/sources & seed catalog items.
        const importRes = await api.authed('POST', '/api/catalog/sources/import', {
          body: {
            content: [
              'https://www.fshare.vn/folder/VIET4KVIP001',
              'https://www.fshare.vn/folder/VIET4KVIP002',
              'https://www.fshare.vn/folder/VIET4KVIP003',
              'https://www.fshare.vn/folder/VIET4KVIP001 # duplicate check',
            ].join('\n'),
          },
        });
        assert.equal(importRes.status, 200, `Catalog import: ${importRes.rawText}`);
        assert.equal(importRes.json?.added, 3);
        assert.equal(importRes.json?.skipped, 1);
        const listSources = await api.authed('GET', '/api/catalog/sources');
        assert.equal(listSources.status, 200);
        assert.equal(listSources.json?.sources?.length, 3);

        seedFshareCatalogItems(path.join(dataDir, 'flasharr.db'));

        // 2) Configure & health-test local mock Torznab XML indexer + YTS mirror.
        const torznabInst = await api.authed('POST', '/api/plugin-instances', {
          body: {
            plugin: 'torznab',
            name: 'Mock Viet Torznab',
            enabled: true,
            settings: {
              url: `${mock.baseUrl}/torznab/api`,
              format: 'torznab',
              min_gap_ms: 0,
            },
            secrets: {
              api_key: TORZNAB_API_KEY,
            },
          },
        });
        assert.equal(torznabInst.status, 201, `Create torznab: ${torznabInst.rawText}`);
        const tzTest = await api.authed(
          'POST',
          `/api/plugin-instances/${torznabInst.json.id}/test`,
        );
        assert.equal(tzTest.status, 200);
        assert.equal(tzTest.json?.healthy, true, `Torznab test failed: ${tzTest.rawText}`);

        const ytsInst = await api.authed('POST', '/api/plugin-instances', {
          body: {
            plugin: 'yts',
            name: 'Mock YTS Mirror',
            enabled: true,
            settings: {
              base_url: mock.baseUrl,
              min_interval_ms: 1500,
            },
            secrets: {},
          },
        });
        assert.equal(ytsInst.status, 201, `Create yts: ${ytsInst.rawText}`);

        // 3) Open `/api/ws`, start `POST /api/searches` for Vietnamese 4K release `Mai (2024)`,
        //    and subscribe to `search:<id>` with `after: 0` so every progressive delta arrives!
        const ws = await openWsSession(wsUrl, api.getCookie());
        try {
          const startRes = await api.authed('POST', '/api/searches', {
            body: {
              media: {
                type: 'movie',
                tmdb: 1189927,
                imdb: 'tt30830167',
                title: 'Mai',
                year: 2024,
              },
              target: { kind: 'movie' },
            },
          });
          assert.equal(startRes.status, 201, `POST /api/searches: ${startRes.rawText}`);
          const searchId = startRes.json.id;
          const topic = startRes.json.topic;
          assert.equal(topic, `search:${searchId}`);

          ws.send({ type: 'subscribe', topic, after: 0 });
          await ws.waitForFrame(
            (f) => f.type === 'subscribed' && f.topic === topic,
            `subscribed:${topic}`,
          );

          await ws.waitForFrame(
            (f) =>
              f.type === 'events' &&
              f.topic === topic &&
              f.items.some((it) => it.event?.kind === 'search_done'),
            `events:${topic}:search_done`,
            20000,
          );

          const searchEvents = ws.frames
            .filter((f) => f.type === 'events' && f.topic === topic)
            .flatMap((f) => f.items.map((it) => it.event));

          const candidateBatches = searchEvents.filter((e) => e.kind === 'search_candidates');
          assert.ok(
            candidateBatches.length >= 2,
            `Expected progressive search_candidates from >= 2 sources, got ${candidateBatches.length}`,
          );
          const candidateSources = new Set(candidateBatches.map((e) => e.source));
          assert.ok(
            candidateSources.has('fshare-catalog'),
            `Expected fshare-catalog candidates, sources=${[...candidateSources].join(',')}`,
          );
          assert.ok(
            candidateSources.has(torznabInst.json.id),
            `Expected torznab candidates, sources=${[...candidateSources].join(',')}`,
          );

          // 4) Verify GET /api/searches/:id snapshot consistency & smart_parse quality ranking!
          const snapRes = await api.authed('GET', `/api/searches/${searchId}`);
          assert.equal(snapRes.status, 200);
          assert.equal(snapRes.json?.state, 'finished');
          const rows = snapRes.json?.rows ?? [];
          assert.ok(rows.length >= 2, `Expected >= 2 ranked release groups, got ${rows.length}`);

          const topRow = rows[0];
          const hdRow = rows.find((r) => r.name.includes('1080p'));
          assert.ok(hdRow, 'Expected 1080p release group in search snapshot');
          assert.ok(
            topRow.name.includes('2160p') &&
              (topRow.name.includes('DV') || topRow.name.includes('DolbyVision')) &&
              topRow.name.includes('VietDub'),
            `Expected top-ranked group to be 2160p VietDub DolbyVision, got ${topRow.name}`,
          );
          assert.ok(
            topRow.quality > hdRow.quality,
            `smart_parse must score 2160p VietDub DV (${topRow.quality}) > 1080p (${hdRow.quality})`,
          );

          // Ensure rows are sorted descending by quality score.
          for (let i = 1; i < rows.length; i += 1) {
            assert.ok(
              rows[i - 1].quality >= rows[i].quality,
              `Snapshot rows out of rank order: ${rows[i - 1].quality} vs ${rows[i].quality}`,
            );
          }

          return `${rows.length} ranked groups across ${candidateSources.size} live sources; top="${topRow.name}" (score=${topRow.quality} > 1080p=${hdRow.quality})`;
        } finally {
          ws.close();
        }
      },
    );

    // ------------------------------------------------------------------------
    // Scenario 4: 1-Click Legacy Radarr v3 & Sonarr v3 Migration (`preview` +
    //             `execute` + `path_mappings` + Probed Files + 100% Idempotency)
    // ------------------------------------------------------------------------
    await runScenario(
      4,
      '1-Click Radarr v3 & Sonarr v3 Migration (Preview + Path Mappings + 100% Idempotency)',
      async () => {
        // Seed local disk files at mapped target paths (`/old/movies -> moviesDir`, `/old/tv -> tvDir`)
        // so migration probes real local containers while rewriting legacy container paths!
        const duneDir = path.join(moviesDir, 'Dune Part Two (2024)');
        mkdirSync(duneDir, { recursive: true });
        writeFileSync(
          path.join(duneDir, 'Dune.Part.Two.2024.1080p.BluRay.x264.mp4'),
          buildSyntheticMp41080pAvc1({ mdatBytes: 16384 }),
        );

        const shogunS01Dir = path.join(tvDir, 'Shogun (2024)', 'Season 01');
        mkdirSync(shogunS01Dir, { recursive: true });
        const shogunEp1Path = path.join(shogunS01Dir, 'Shogun.2024.S01E01.1080p.WEB-DL.mkv');
        writeFileSync(
          shogunEp1Path,
          buildSyntheticMkv({
            width: 1920,
            height: 1080,
            hdr10: false,
            subLangs: [],
            clusterBytes: 16384,
          }),
        );

        // 1) Preview Radarr v3 & Sonarr v3
        const radarrPreview = await api.authed('POST', '/api/library/migrate/arr/preview', {
          body: {
            kind: 'radarr',
            url: `${mock.baseUrl}/radarr`,
            api_key: RADARR_API_KEY,
          },
        });
        assert.equal(radarrPreview.status, 200, `Radarr preview: ${radarrPreview.rawText}`);
        assert.equal(radarrPreview.json?.titles_count, 2);
        assert.equal(radarrPreview.json?.quality_profiles, 1);
        assert.equal(radarrPreview.json?.files_count, 1);

        const sonarrPreview = await api.authed('POST', '/api/library/migrate/arr/preview', {
          body: {
            kind: 'sonarr',
            url: `${mock.baseUrl}/sonarr`,
            api_key: SONARR_API_KEY,
          },
        });
        assert.equal(sonarrPreview.status, 200, `Sonarr preview: ${sonarrPreview.rawText}`);
        assert.equal(sonarrPreview.json?.titles_count, 1);
        assert.equal(sonarrPreview.json?.episodes_count, 3);
        assert.equal(sonarrPreview.json?.files_count, 1);

        // 2) Execute first migration with `/old/movies -> moviesDir` and `/old/tv -> tvDir`
        const radarrExec1 = await api.authed('POST', '/api/library/migrate/arr', {
          body: {
            kind: 'radarr',
            url: `${mock.baseUrl}/radarr`,
            api_key: RADARR_API_KEY,
            path_mappings: [{ from: '/old/movies', to: moviesDir }],
          },
        });
        assert.equal(radarrExec1.status, 200, `Radarr migrate #1: ${radarrExec1.rawText}`);
        assert.equal(radarrExec1.json?.movies_imported, 2);
        assert.equal(radarrExec1.json?.profiles_imported, 1);
        assert.equal(radarrExec1.json?.files_linked, 1);
        assert.equal(radarrExec1.json?.wanted_queued, 1);

        const sonarrExec1 = await api.authed('POST', '/api/library/migrate/arr', {
          body: {
            kind: 'sonarr',
            url: `${mock.baseUrl}/sonarr`,
            api_key: SONARR_API_KEY,
            path_mappings: [{ from: '/old/tv', to: tvDir }],
          },
        });
        assert.equal(sonarrExec1.status, 200, `Sonarr migrate #1: ${sonarrExec1.rawText}`);
        assert.equal(sonarrExec1.json?.series_imported, 1);
        assert.equal(sonarrExec1.json?.episodes_imported, 3);
        assert.equal(sonarrExec1.json?.profiles_imported, 1);
        assert.equal(sonarrExec1.json?.files_linked, 1);

        await api.authed('POST', '/api/library/sync');
        const moviesAfter1 = await api.authed('GET', '/api/library/movies');
        const seriesAfter1 = await api.authed('GET', '/api/library/series');
        const collectionsAfter1 = await api.authed(
          'GET',
          '/api/arr/config/collections?library=radarr',
        );
        assert.equal(moviesAfter1.json?.total, 2);
        assert.equal(seriesAfter1.json?.total, 1);
        assert.ok(
          collectionsAfter1.json?.some((c) => c.title === 'Dune Collection'),
          'Expected migrated Radarr Dune Collection',
        );

        // 3) Re-run exact same Radarr & Sonarr migrations -> assert 100% IDEMPOTENCY!
        const radarrExec2 = await api.authed('POST', '/api/library/migrate/arr', {
          body: {
            kind: 'radarr',
            url: `${mock.baseUrl}/radarr`,
            api_key: RADARR_API_KEY,
            path_mappings: [{ from: '/old/movies', to: moviesDir }],
          },
        });
        assert.equal(radarrExec2.status, 200, `Radarr migrate #2: ${radarrExec2.rawText}`);
        assert.equal(radarrExec2.json?.movies_imported, 0, 'Idempotent re-run must add 0 movies');
        assert.equal(
          radarrExec2.json?.profiles_imported,
          0,
          'Idempotent re-run must add 0 profiles',
        );

        const sonarrExec2 = await api.authed('POST', '/api/library/migrate/arr', {
          body: {
            kind: 'sonarr',
            url: `${mock.baseUrl}/sonarr`,
            api_key: SONARR_API_KEY,
            path_mappings: [{ from: '/old/tv', to: tvDir }],
          },
        });
        assert.equal(sonarrExec2.status, 200, `Sonarr migrate #2: ${sonarrExec2.rawText}`);
        assert.equal(sonarrExec2.json?.series_imported, 0, 'Idempotent re-run must add 0 series');
        assert.equal(
          sonarrExec2.json?.episodes_imported,
          0,
          'Idempotent re-run must add 0 duplicate episodes',
        );
        assert.equal(
          sonarrExec2.json?.profiles_imported,
          0,
          'Idempotent re-run must add 0 profiles',
        );

        await api.authed('POST', '/api/library/sync');
        const moviesAfter2 = await api.authed('GET', '/api/library/movies');
        const seriesAfter2 = await api.authed('GET', '/api/library/series');
        assert.equal(moviesAfter2.json?.total, 2, 'Zero duplicate movie rows after 2nd migration');
        assert.equal(seriesAfter2.json?.total, 1, 'Zero duplicate series rows after 2nd migration');

        const shogun = seriesAfter2.json.items.find((s) => s.title === 'Shogun');
        assert.ok(shogun, 'Expected migrated Shogun series');
        shogunSeriesId = shogun.library_id;
        const shogunDetail = await api.authed('GET', `/api/library/series/${shogunSeriesId}`);
        assert.equal(shogunDetail.json?.episodes?.length, 3, 'Zero duplicate episode rows');

        return 'Radarr (2 movies, 1 collection, 1 file) + Sonarr (1 series, 2 seasons, 3 eps, 1 file) imported & 2nd pass 100% idempotent';
      },
    );

    // ------------------------------------------------------------------------
    // Scenario 5: Pure-Rust `MediaProbe` (`MKV EBML` + `MP4 ISO-BMFF`),
    //             Pure-Rust `Unpackerr` (`.zip`) & `MZ` Malware Rejection
    // ------------------------------------------------------------------------
    await runScenario(
      5,
      'Pure-Rust MediaProbe (2160p HEVC MKV + 1080p avc1 MP4), Unpackerr .zip & MZ Malware Guard',
      async () => {
        // 1) Valid 3840x2160 HEVC + HDR10 + embedded `eng` MKV
        const inceptionDir = path.join(moviesDir, 'Inception (2010)');
        mkdirSync(inceptionDir, { recursive: true });
        writeFileSync(
          path.join(inceptionDir, 'Inception (2010).mkv'),
          buildSyntheticMkv({
            videoCodecId: 'V_MPEGH/ISO/HEVC',
            width: 3840,
            height: 2160,
            hdr10: true,
            audioLang: 'eng',
            subLangs: ['eng'],
            clusterBytes: 32768,
          }),
        );

        // 2) Valid 1920x1080 avc1 (H.264) + AAC MP4 (no embedded subtitles)
        const parasiteDir = path.join(moviesDir, 'Parasite (2019)');
        mkdirSync(parasiteDir, { recursive: true });
        writeFileSync(
          path.join(parasiteDir, 'Parasite (2019).mp4'),
          buildSyntheticMp41080pAvc1({ mdatBytes: 24576 }),
        );

        // 3) Valid 1080p HEVC MKV + companion `.zip` archive verifying `RealFileOps` Unpackerr
        const matrixDir = path.join(moviesDir, 'The Matrix (1999)');
        mkdirSync(matrixDir, { recursive: true });
        const matrixMkv = buildSyntheticMkv({
          videoCodecId: 'V_MPEGH/ISO/HEVC',
          width: 1920,
          height: 1080,
          hdr10: false,
          audioLang: 'eng',
          subLangs: [],
          clusterBytes: 16384,
        });
        writeFileSync(path.join(matrixDir, 'The Matrix (1999).mkv'), matrixMkv);
        writeFileSync(
          path.join(matrixDir, 'The.Matrix.1999.Extras.zip'),
          buildSingleFileZip('The Matrix (1999).en.srt', Buffer.from('1\n00:00:01,000 --> 00:00:03,000\nWake up, Neo.\n')),
        );

        // 4) Disguised Windows PE/MZ executable pretending to be a 1080p MKV!
        const evilDir = path.join(moviesDir, 'Evil Movie (2024)');
        mkdirSync(evilDir, { recursive: true });
        const peExePayload = Buffer.alloc(4096, 0x90);
        Buffer.from('MZ\x90\x00\x03\x00\x00\x00This program cannot be run in DOS mode.', 'binary').copy(
          peExePayload,
          0,
        );
        writeFileSync(path.join(evilDir, 'Evil.Movie.2024.1080p.mkv'), peExePayload);

        // Run existing-disk scan!
        const scanRes = await api.authed('POST', '/api/library/scan', {
          body: { kind: 'movie' },
        });
        assert.equal(scanRes.status, 200, `POST /api/library/scan: ${scanRes.rawText}`);
        assert.equal(
          scanRes.json?.movies_adopted,
          3,
          `Expected 3 valid movies adopted (Inception, Parasite, The Matrix), got ${scanRes.rawText}`,
        );
        assert.equal(scanRes.json?.files_adopted, 3);

        // Verify pure-Rust Unpackerr extracted `.unpacked/The Matrix (1999).en.srt` + `.complete` marker!
        assert.ok(
          existsSync(path.join(matrixDir, '.unpacked', '.complete')),
          'Unpackerr must write .unpacked/.complete marker',
        );
        assert.ok(
          existsSync(path.join(matrixDir, '.unpacked', 'The Matrix (1999).en.srt')),
          'Unpackerr must extract archive entry into .unpacked/',
        );

        // Verify `MZ` Windows PE fake-video malware was rejected!
        const evilRejection = (scanRes.json?.unmatched_files ?? []).find((u) =>
          u.path.includes('Evil.Movie.2024.1080p.mkv'),
        );
        assert.ok(
          evilRejection,
          `Expected Evil.Movie.2024.1080p.mkv in unmatched_files, got ${JSON.stringify(scanRes.json?.unmatched_files)}`,
        );
        assert.ok(
          evilRejection.reason.includes('probe_rejected') && evilRejection.reason.includes('PE/MZ'),
          `Expected PE/MZ probe_rejected reason, got: ${evilRejection.reason}`,
        );

        await api.authed('POST', '/api/library/sync');
        const moviesRes = await api.authed('GET', '/api/library/movies');
        assert.ok(
          !moviesRes.json.items.some((m) => m.title.toLowerCase().includes('evil')),
          'Disguised MZ executable must NEVER be imported into library_movies',
        );
        const matrixRow = moviesRes.json.items.find((m) => m.title === 'The Matrix');
        assert.ok(matrixRow?.has_file, 'Unpacked Matrix MKV must be adopted with has_file=true');
        matrixMovieId = matrixRow.library_id;

        // Inspect probed container headers via GET /api/subtitles/file/:id
        let mkvProbe = null;
        let mp4Probe = null;
        for (let fid = 1; fid <= 15; fid += 1) {
          const tr = await api.authed('GET', `/api/subtitles/file/${fid}`);
          if (tr.status !== 200) continue;
          if (tr.json?.relative_path?.includes('Inception (2010).mkv')) {
            mkvFileId = fid;
            mkvProbe = tr.json.probe;
          } else if (tr.json?.relative_path?.includes('Parasite (2019).mp4')) {
            mp4FileId = fid;
            mp4Probe = tr.json.probe;
          }
        }
        assert.ok(mkvProbe && mkvFileId > 0, 'Must locate probed Inception MKV file_id');
        assert.equal(mkvProbe.container, 'matroska');
        assert.equal(mkvProbe.video_tracks?.[0]?.width, 3840);
        assert.equal(mkvProbe.video_tracks?.[0]?.height, 2160);
        assert.equal(mkvProbe.video_tracks?.[0]?.codec, 'HEVC');
        assert.equal(mkvProbe.video_tracks?.[0]?.hdr_hint, 'HDR10');
        assert.ok(
          mkvProbe.subtitle_tracks?.some((s) =>
            ['en', 'eng'].includes((s.language ?? '').toLowerCase()),
          ),
          'MKV probe must report embedded English subtitle track',
        );

        assert.ok(mp4Probe && mp4FileId > 0, 'Must locate probed Parasite MP4 file_id');
        assert.equal(mp4Probe.container, 'mp4');
        assert.equal(mp4Probe.video_tracks?.[0]?.width, 1920);
        assert.equal(mp4Probe.video_tracks?.[0]?.height, 1080);
        assert.equal(mp4Probe.video_tracks?.[0]?.codec, 'H.264');
        assert.equal(mp4Probe.audio_tracks?.[0]?.codec, 'AAC');

        return `MKV(3840x2160 HEVC HDR10 + eng sub) & MP4(1920x1080 H.264/AAC) & .zip Unpackerr adopted; PE/MZ malware rejected ("${evilRejection.reason}")`;
      },
    );

    // ------------------------------------------------------------------------
    // Scenario 6: Bazarr-Lite (`VI` + `EN`) Automatic & Interactive Subtitles
    // ------------------------------------------------------------------------
    await runScenario(
      6,
      'Bazarr-Lite (VI + EN) Auto-Ensure (Embedded EN Skip + .zip VI) & Interactive MP4 Search/Download',
      async () => {
        // Test unsaved OpenSubtitles & Podnapisi health probes + create live Subdl provider.
        const osProbe = await api.authed('POST', '/api/plugins/opensubtitles/test', {
          body: {
            settings: { url: mock.baseUrl },
            secrets: { api_key: OPENSUB_API_KEY },
          },
        });
        assert.equal(osProbe.status, 200);
        assert.equal(osProbe.json?.healthy, true, `OpenSubtitles probe: ${osProbe.rawText}`);

        const podProbe = await api.authed('POST', '/api/plugins/podnapisi/test', {
          body: {
            settings: { url: mock.baseUrl },
            secrets: {},
          },
        });
        assert.equal(podProbe.status, 200);
        assert.equal(podProbe.json?.healthy, true, `Podnapisi probe: ${podProbe.rawText}`);

        const subdlInst = await api.authed('POST', '/api/plugin-instances', {
          body: {
            plugin: 'subdl',
            name: 'Mock Subdl Vietnamese',
            enabled: true,
            settings: {
              url: mock.baseUrl,
              download_url: mock.baseUrl,
            },
            secrets: {
              api_key: SUBDL_API_KEY,
            },
          },
        });
        assert.equal(subdlInst.status, 201, `Create subdl: ${subdlInst.rawText}`);
        const subdlTest = await api.authed(
          'POST',
          `/api/plugin-instances/${subdlInst.json.id}/test`,
        );
        assert.equal(subdlTest.json?.healthy, true);

        const viDownloadsBefore = mock.stats.viZipDownloads;
        const enDownloadsBefore = mock.stats.enZipDownloads;

        // 1) Automatic `POST /api/subtitles/auto/:mkv_file_id` (`languages: ["vi", "en"]`)
        const autoRes = await api.authed('POST', `/api/subtitles/auto/${mkvFileId}`, {
          body: { languages: ['vi', 'en'], force: false },
        });
        assert.equal(autoRes.status, 200, `Auto subtitles: ${autoRes.rawText}`);
        const enOut = autoRes.json.find((o) => o.language === 'en');
        const viOut = autoRes.json.find((o) => o.language === 'vi');
        assert.equal(enOut?.status, 'already_embedded', 'Embedded EN must return already_embedded');
        assert.equal(
          mock.stats.enZipDownloads - enDownloadsBefore,
          0,
          'Embedded EN must trigger 0 English HTTP downloads',
        );
        assert.equal(viOut?.status, 'downloaded', 'Missing VI must download from .zip');
        assert.equal(mock.stats.viZipDownloads - viDownloadsBefore, 1);

        const mkvViSrtPath = path.join(moviesDir, 'Inception (2010)', 'Inception (2010).vi.srt');
        assert.ok(existsSync(mkvViSrtPath), 'Expected Inception (2010).vi.srt on disk');
        const mkvViContent = readFileSync(mkvViSrtPath, 'utf8');
        assert.ok(!mkvViContent.startsWith('\uFEFF'), 'UTF-8 BOM must be stripped');
        assert.ok(
          mkvViContent.includes(VIET_SRT_LINE),
          `Expected intact Vietnamese UTF-8 diacritics, got: ${mkvViContent}`,
        );

        const mkvTracksAfter = await api.authed('GET', `/api/subtitles/file/${mkvFileId}`);
        assert.equal(mkvTracksAfter.status, 200);
        assert.ok(
          mkvTracksAfter.json?.subtitles?.some(
            (s) => s.language === 'vi' && s.format === 'srt' && s.provider === 'subdl',
          ),
          'GET /api/subtitles/file/:mkv_file_id must list stored Vietnamese .srt sidecar',
        );

        // 2) Interactive `POST /api/subtitles/search` + `POST /api/subtitles/download` on MP4!
        const searchRes = await api.authed('POST', '/api/subtitles/search', {
          body: {
            file_id: mp4FileId,
            languages: ['vi', 'en'],
          },
        });
        assert.equal(searchRes.status, 200, `Subtitle search: ${searchRes.rawText}`);
        assert.ok(Array.isArray(searchRes.json) && searchRes.json.length >= 2);
        const viCand = searchRes.json.find((c) => c.language === 'vi');
        assert.ok(viCand, 'Expected ranked Vietnamese candidate for MP4');
        assert.equal(typeof viCand.score, 'number');

        const dlRes = await api.authed('POST', '/api/subtitles/download', {
          body: {
            file_id: mp4FileId,
            provider: viCand.provider,
            download_id: viCand.download_id,
            language: viCand.language,
            release_name: viCand.release_name,
            format: viCand.format,
          },
        });
        assert.equal(dlRes.status, 200, `Subtitle download: ${dlRes.rawText}`);
        assert.equal(dlRes.json?.language, 'vi');

        const mp4ViSrtPath = path.join(moviesDir, 'Parasite (2019)', 'Parasite (2019).vi.srt');
        assert.ok(existsSync(mp4ViSrtPath), 'Expected Parasite (2019).vi.srt on disk');
        assert.ok(readFileSync(mp4ViSrtPath, 'utf8').includes(VIET_SRT_LINE));

        const mp4TracksAfter = await api.authed('GET', `/api/subtitles/file/${mp4FileId}`);
        assert.ok(
          mp4TracksAfter.json?.subtitles?.some((s) => s.language === 'vi' && s.format === 'srt'),
          'MP4 file tracks must include interactively downloaded .vi.srt',
        );

        return 'MKV auto(en=already_embedded [0 HTTP dl], vi=downloaded .zip) + MP4 interactive search/download UTF-8 diacritics verified';
      },
    );

    // ------------------------------------------------------------------------
    // Scenario 7: Embedded Library Operations (Edit, MonitorScope, Calendar,
    //             In-Use Profile Deletion Refusal, Episode File & Title Delete)
    // ------------------------------------------------------------------------
    await runScenario(
      7,
      'Embedded Library Operations (Edit, MonitorScope, Calendar, Profile Guard, File & Title Delete)',
      async () => {
        // 1) PATCH movie & series + bulk movie editor
        const patchMovie = await api.authed('PATCH', `/api/library/movies/${matrixMovieId}`, {
          body: { monitored: false, tags: ['cyberpunk-classic'] },
        });
        assert.equal(patchMovie.status, 200, `PATCH movie: ${patchMovie.rawText}`);

        const patchSeries = await api.authed('PATCH', `/api/library/series/${shogunSeriesId}`, {
          body: { monitored: true, tags: ['jidaigeki'] },
        });
        assert.equal(patchSeries.status, 200, `PATCH series: ${patchSeries.rawText}`);

        const bulkMovie = await api.authed('POST', '/api/library/movies/editor', {
          body: { ids: [matrixMovieId], monitored: true },
        });
        assert.equal(bulkMovie.status, 200);
        assert.equal(bulkMovie.json?.changed, 1);

        // 2) PUT /api/library/series/:id/monitor across episode, season, and series scopes
        const monEp = await api.authed('PUT', `/api/library/series/${shogunSeriesId}/monitor`, {
          body: { scope: 'episode', season: 1, episode: 2, monitored: false },
        });
        assert.equal(monEp.status, 200, `Episode monitor: ${monEp.rawText}`);
        assert.equal(monEp.json?.changed, 1);

        const monSeason = await api.authed(
          'PUT',
          `/api/library/series/${shogunSeriesId}/monitor`,
          {
            body: { scope: 'season', season: 1, monitored: true },
          },
        );
        assert.equal(monSeason.status, 200, `Season monitor: ${monSeason.rawText}`);
        assert.ok(monSeason.json?.changed >= 1);

        const monSeriesOff = await api.authed(
          'PUT',
          `/api/library/series/${shogunSeriesId}/monitor`,
          {
            body: { scope: 'series', monitored: false },
          },
        );
        assert.equal(monSeriesOff.status, 200);
        await api.authed('POST', '/api/library/sync');
        let shogunDetail = await api.authed('GET', `/api/library/series/${shogunSeriesId}`);
        assert.equal(shogunDetail.json?.series?.monitored, false);

        const monSeriesOn = await api.authed(
          'PUT',
          `/api/library/series/${shogunSeriesId}/monitor`,
          {
            body: { scope: 'series', monitored: true },
          },
        );
        assert.equal(monSeriesOn.status, 200);
        await api.authed('POST', '/api/library/sync');
        shogunDetail = await api.authed('GET', `/api/library/series/${shogunSeriesId}`);
        assert.equal(shogunDetail.json?.series?.monitored, true);

        // 3) GET /api/library/calendar?start=...&end=... returning scheduled episodes & movies
        const todayIso = new Date().toISOString().slice(0, 10);
        const nextWeekIso = new Date(Date.now() + 7 * 86400 * 1000).toISOString().slice(0, 10);
        const calRes = await api.authed(
          'GET',
          `/api/library/calendar?start=${todayIso}&end=${nextWeekIso}`,
        );
        assert.equal(calRes.status, 200, `Calendar: ${calRes.rawText}`);
        const calTitles = (calRes.json?.items ?? []).map((i) => i.title);
        assert.ok(
          calTitles.some((t) => t.includes('Shogun')),
          `Expected upcoming Shogun episode in calendar, got ${JSON.stringify(calTitles)}`,
        );
        assert.ok(
          calTitles.some((t) => t.includes('Furiosa')),
          `Expected upcoming Furiosa movie in calendar, got ${JSON.stringify(calTitles)}`,
        );

        // 4) In-use quality profile deletion refusal (readable 4xx JSON error, NEVER 500!)
        const profilesRes = await api.authed('GET', '/api/arr/config/quality-profiles');
        assert.equal(profilesRes.status, 200);
        const cinephileProfile = profilesRes.json.find((p) => p.name === 'Cinephile 4K Remux');
        assert.ok(cinephileProfile, 'Expected migrated Cinephile 4K Remux profile');

        const refuseDel = await api.authed(
          'DELETE',
          `/api/arr/config/quality-profiles/${cinephileProfile.id}`,
        );
        assert.ok(
          refuseDel.status >= 400 && refuseDel.status < 500,
          `In-use quality profile delete must return 4xx (never 500), got ${refuseDel.status}: ${refuseDel.rawText}`,
        );
        assert.ok(
          /in use|used by/i.test(refuseDel.json?.error?.message ?? ''),
          `Expected readable in-use error message, got ${refuseDel.rawText}`,
        );

        // Saving & deleting an UNUSED quality profile succeeds cleanly.
        const tempProfile = await api.authed('POST', '/api/arr/config/quality-profiles', {
          body: { id: 0, name: 'Ephemeral Unused Profile', items: ['WEB-DL-1080p'] },
        });
        assert.equal(tempProfile.status, 200);
        const okDelProfile = await api.authed(
          'DELETE',
          `/api/arr/config/quality-profiles/${tempProfile.json.id}`,
        );
        assert.equal(okDelProfile.status, 200);

        // 5) Single episode file deletion (`DELETE /api/library/series/files/:id`)
        const ep1 = shogunDetail.json.episodes.find((e) => e.season === 1 && e.episode === 1);
        assert.ok(ep1?.file_id, 'Expected Shogun S01E01 file_id');
        const shogunEp1DiskPath = path.join(
          tvDir,
          'Shogun (2024)',
          'Season 01',
          'Shogun.2024.S01E01.1080p.WEB-DL.mkv',
        );
        assert.ok(existsSync(shogunEp1DiskPath));

        const delEpFile = await api.authed('DELETE', `/api/library/series/files/${ep1.file_id}`);
        assert.equal(delEpFile.status, 200, `Delete episode file: ${delEpFile.rawText}`);
        assert.equal(delEpFile.json?.files_removed, 1);
        assert.equal(
          existsSync(shogunEp1DiskPath),
          false,
          'Single episode file deletion must remove file from disk',
        );

        // 6) Title deletion with `delete_files=true` removing movie file from disk!
        const matrixDiskFile = path.join(moviesDir, 'The Matrix (1999)', 'The Matrix (1999).mkv');
        assert.ok(existsSync(matrixDiskFile));
        const delTitle = await api.authed(
          'DELETE',
          `/api/library/movies/${matrixMovieId}?delete_files=true`,
        );
        assert.equal(delTitle.status, 200, `Delete movie title: ${delTitle.rawText}`);
        assert.ok(delTitle.json?.files_removed >= 1);
        assert.equal(
          existsSync(matrixDiskFile),
          false,
          'DELETE /api/library/movies/:id?delete_files=true must remove movie file from disk',
        );

        await api.authed('POST', '/api/library/sync');
        const moviesAfterDel = await api.authed('GET', '/api/library/movies');
        assert.ok(
          !moviesAfterDel.json.items.some((m) => m.library_id === matrixMovieId),
          'Deleted movie title must be gone from GET /api/library/movies',
        );

        return `PATCH/editor, 3 MonitorScopes, Calendar(${calRes.json.items.length}), in-use profile ${refuseDel.status} guard, ep-file & title delete_files verified`;
      },
    );

    // ------------------------------------------------------------------------
    // Scenario 8: Jellyfin & Emby Targeted Refresh Notification (`path_from`
    //             -> `path_to` Mapped `/Library/Media/Updated` on Live Import)
    // ------------------------------------------------------------------------
    await runScenario(
      8,
      'Jellyfin & Emby Health Probes + Live Post-Import Mapped /Library/Media/Updated',
      async () => {
        const jfCreate = await api.authed('POST', '/api/plugin-instances', {
          body: {
            plugin: 'jellyfin',
            name: 'Mock Jellyfin v3',
            enabled: true,
            settings: {
              url: mock.baseUrl,
              path_from: moviesDir,
              path_to: '/jellyfin/movies',
            },
            secrets: {
              api_key: JELLYFIN_TOKEN,
            },
          },
        });
        assert.equal(jfCreate.status, 201, `Create jellyfin: ${jfCreate.rawText}`);
        jellyfinInstanceId = jfCreate.json.id;

        const jfTest = await api.authed('POST', `/api/plugin-instances/${jellyfinInstanceId}/test`);
        assert.equal(jfTest.status, 200);
        assert.equal(jfTest.json?.healthy, true, `Jellyfin test: ${jfTest.rawText}`);
        assert.ok(mock.stats.jellyfinInfoHits >= 1);

        const embyCreate = await api.authed('POST', '/api/plugin-instances', {
          body: {
            plugin: 'emby',
            name: 'Mock Emby v3',
            enabled: true,
            settings: {
              url: mock.baseUrl,
              path_from: moviesDir,
              path_to: '/emby/movies',
            },
            secrets: {
              api_key: EMBY_TOKEN,
            },
          },
        });
        assert.equal(embyCreate.status, 201, `Create emby: ${embyCreate.rawText}`);
        embyInstanceId = embyCreate.json.id;

        const embyTest = await api.authed('POST', `/api/plugin-instances/${embyInstanceId}/test`);
        assert.equal(embyTest.status, 200);
        assert.equal(embyTest.json?.healthy, true, `Emby test: ${embyTest.rawText}`);
        assert.ok(mock.stats.embyInfoHits >= 1);

        // Submit a live HTTP Range acquisition correlated to our monitored missing library movie
        // `Furiosa: A Mad Max Saga` (`tmdb: 786892`) so `Placement` + `EmbeddedLibraryManager`
        // imports the hardlinked 2160p MKV and fires `RegistryPostImportHook` -> `/Library/Media/Updated`!
        const furiosaAcq = await api.authed('POST', '/api/acquisitions', {
          body: {
            url: `${mock.baseUrl}/media/Furiosa.2024.2160p.WEB-DL.HEVC.mkv`,
            media: {
              type: 'movie',
              tmdb: 786892,
              title: 'Furiosa: A Mad Max Saga',
              year: 2024,
            },
            target: { kind: 'movie' },
          },
        });
        assert.equal(furiosaAcq.status, 201, `Furiosa acquisition: ${furiosaAcq.rawText}`);

        // Wait for acquisition completion + async PostImportHook notification delivery.
        let furiosaDone = false;
        for (let i = 0; i < 60; i += 1) {
          const cur = await api.authed('GET', `/api/acquisitions/${furiosaAcq.json.id}`);
          if (cur.json?.state === 'completed') {
            furiosaDone = true;
            if (mock.stats.jellyfinUpdates.length > 0 && mock.stats.embyUpdates.length > 0) {
              break;
            }
          }
          await sleep(100);
        }
        assert.ok(furiosaDone, 'Furiosa acquisition must complete placement & embedded import');

        // Allow brief tick for PostImportHook (runs after Bazarr-lite auto-subtitle ensure).
        for (let i = 0; i < 30; i += 1) {
          if (mock.stats.jellyfinUpdates.length > 0 && mock.stats.embyUpdates.length > 0) break;
          await sleep(100);
        }

        assert.ok(
          mock.stats.jellyfinUpdates.length >= 1,
          `Expected Jellyfin /Library/Media/Updated payload, got ${JSON.stringify(mock.stats.jellyfinUpdates)}`,
        );
        const jfPath = mock.stats.jellyfinUpdates[0]?.Path ?? mock.stats.jellyfinUpdates[0]?.path ?? '';
        assert.ok(
          jfPath.startsWith('/jellyfin/movies/'),
          `Expected mapped /jellyfin/movies/... path, got "${jfPath}"`,
        );

        assert.ok(
          mock.stats.embyUpdates.length >= 1,
          `Expected Emby /Library/Media/Updated payload, got ${JSON.stringify(mock.stats.embyUpdates)}`,
        );
        const embyPath = mock.stats.embyUpdates[0]?.Path ?? mock.stats.embyUpdates[0]?.path ?? '';
        assert.ok(
          embyPath.startsWith('/emby/movies/'),
          `Expected mapped /emby/movies/... path, got "${embyPath}"`,
        );

        // Also verify hardlinked placed file SHA-256 matches `expectedFastImportSha256`!
        const localPlacedPath = jfPath.replace('/jellyfin/movies', moviesDir);
        assert.ok(existsSync(localPlacedPath), `Expected hardlinked file at ${localPlacedPath}`);
        assert.equal(sha256Hex(readFileSync(localPlacedPath)), expectedFastImportSha256);
        assert.ok(
          statSync(localPlacedPath).nlink >= 2,
          'Hardlink placement must share inode (nlink >= 2) between downloads and movies',
        );

        return `Jellyfin("${jfPath}") & Emby("${embyPath}") notified + hardlink(nlink>=2) SHA-256 verified`;
      },
    );

    // ------------------------------------------------------------------------
    // Scenario 9: Automation Loops, Wanted/Cutoff, History/Blocklist &
    //             System Logs (Filter + Redaction) / Storage Capacity
    // ------------------------------------------------------------------------
    await runScenario(
      9,
      'Automation Tasks (5/5), Wanted Missing/Cutoff, History/Blocklist & Logs/Storage',
      async () => {
        // 1) Trigger all 5 supervised automation tasks
        const tasksBefore = await api.authed('GET', '/api/arr/tasks');
        assert.equal(tasksBefore.status, 200);
        const taskNames = [
          'air_date_gates',
          'rss_sync',
          'wanted_search',
          'metadata_refresh',
          'library_rescan',
        ];
        for (const name of taskNames) {
          const runRes = await api.authed('POST', '/api/arr/tasks/run', {
            body: { task_name: name },
          });
          assert.equal(runRes.status, 200, `Run task ${name}: ${runRes.rawText}`);
          assert.ok(String(runRes.json?.id ?? '').includes('embedded:'));
        }
        const tasksAfter = await api.authed('GET', '/api/arr/tasks');
        assert.ok(
          tasksAfter.json.items.every((t) => typeof t.last_execution === 'number'),
          'All 5 tasks must record last_execution timestamps',
        );

        // 2) Verify `/api/arr/wanted/missing` & `/api/arr/wanted/cutoff`
        // Shogun has missing monitored episodes -> must appear in `wanted/missing`.
        // Dune: Part Two has a 1080p file under `Cinephile 4K Remux` (cutoff WEBDL-2160p) -> `wanted/cutoff`!
        const missingRes = await api.authed('GET', '/api/arr/wanted/missing');
        assert.equal(missingRes.status, 200);
        assert.ok(
          Array.isArray(missingRes.json?.items) && missingRes.json.items.length >= 1,
          `Expected >= 1 missing wanted item, got ${missingRes.rawText}`,
        );

        const cutoffRes = await api.authed('GET', '/api/arr/wanted/cutoff');
        assert.equal(cutoffRes.status, 200);
        assert.ok(Array.isArray(cutoffRes.json?.items));
        assert.ok(
          cutoffRes.json.items.some((w) => w.title.includes('Dune')),
          `Expected Dune: Part Two (1080p < 2160p cutoff) in /api/arr/wanted/cutoff, got ${cutoffRes.rawText}`,
        );

        // 3) Verify `/api/arr/history` (contains Furiosa import!) & `/api/arr/blocklist`
        const historyRes = await api.authed('GET', '/api/arr/history');
        assert.equal(historyRes.status, 200);
        assert.ok(
          Array.isArray(historyRes.json?.items) && historyRes.json.items.length >= 1,
          'Expected >= 1 history entry after Furiosa live import',
        );

        const blocklistRes = await api.authed('GET', '/api/arr/blocklist');
        assert.equal(blocklistRes.status, 200);
        assert.ok(Array.isArray(blocklistRes.json?.items));
        const clearBl = await api.authed('DELETE', '/api/arr/blocklist');
        assert.equal(clearBl.status, 200);

        // 4) Verify `/api/system/logs` (`level=INFO` filter, bad level 400, secret redaction)
        const logsInfo = await api.authed('GET', '/api/system/logs?level=INFO&limit=200');
        assert.equal(logsInfo.status, 200);
        assert.ok(Array.isArray(logsInfo.json) && logsInfo.json.length >= 1);
        assert.ok(
          logsInfo.json.every((entry) => ['INFO', 'WARN', 'ERROR'].includes(entry.level)),
          'level=INFO must filter out DEBUG/TRACE entries',
        );

        const allLogText = JSON.stringify(logsInfo.json);
        for (const secret of [
          ADMIN_PASS,
          adminApiKey,
          SUBDL_API_KEY,
          OPENSUB_API_KEY,
          TORZNAB_API_KEY,
          JELLYFIN_TOKEN,
          EMBY_TOKEN,
          RADARR_API_KEY,
          SONARR_API_KEY,
        ]) {
          assert.ok(
            !allLogText.includes(secret),
            `Plaintext secret leaked in /api/system/logs: ${secret.slice(0, 6)}…`,
          );
        }

        const badLevel = await api.authed('GET', '/api/system/logs?level=BOGUS');
        assert.equal(badLevel.status, 400, 'Invalid log level must return 400');

        // 5) Verify `/api/system/storage` non-zero `total_bytes` & `free_bytes`
        const storageRes = await api.authed('GET', '/api/system/storage');
        assert.equal(storageRes.status, 200);
        assert.equal(storageRes.json?.length, 3);
        for (const root of storageRes.json) {
          assert.equal(root.configured, true);
          assert.equal(root.exists, true);
          assert.ok(root.total_bytes > 0, `${root.key} total_bytes must be > 0`);
          assert.ok(root.free_bytes > 0, `${root.key} free_bytes must be > 0`);
        }

        return `5/5 tasks run, missing=${missingRes.json.items.length}, cutoff=${cutoffRes.json.items.length}, history=${historyRes.json.items.length}, logs=${logsInfo.json.length} (0 secret leaks), 3 storage roots > 0 B`;
      },
    );

    // ------------------------------------------------------------------------
    // Scenario 10: 30-Request Concurrent API Stress Burst (`p95 < 250 ms`)
    // ------------------------------------------------------------------------
    await runScenario(
      10,
      '30-Request Concurrent Authenticated API Stress Burst (SQLite Pool & p95 < 250 ms)',
      async () => {
        const endpoints = [
          '/api/library/movies',
          '/api/library/series',
          '/api/acquisitions',
          '/api/arr/tasks',
          '/api/system/storage',
          '/api/plugins',
        ];
        const burstTargets = [];
        for (let wave = 0; wave < 5; wave += 1) {
          for (const ep of endpoints) {
            burstTargets.push(ep);
          }
        }
        assert.equal(burstTargets.length, 30);

        const burstStarted = performance.now();
        const outcomes = await Promise.all(
          burstTargets.map(async (ep) => {
            const t0 = performance.now();
            const res = await api.authed('GET', ep);
            const latencyMs = performance.now() - t0;
            return { ep, status: res.status, latencyMs };
          }),
        );
        const wallMs = Number((performance.now() - burstStarted).toFixed(1));

        const okCount = outcomes.filter((o) => o.status === 200).length;
        assert.equal(
          okCount,
          30,
          `Expected 30/30 concurrent GETs to return 200, got ${okCount}/30: ${JSON.stringify(outcomes.filter((o) => o.status !== 200))}`,
        );

        const sortedLatencies = outcomes.map((o) => o.latencyMs).sort((a, b) => a - b);
        const p50Ms = Number(percentile(sortedLatencies, 50).toFixed(2));
        const p95Ms = Number(percentile(sortedLatencies, 95).toFixed(2));
        const maxMs = Number(sortedLatencies.at(-1).toFixed(2));
        const rssMiB = readProcRssMiB(serverProc.pid);

        assert.ok(
          p95Ms < 250,
          `Concurrent 30-request burst p95 latency (${p95Ms} ms) exceeded 250 ms budget!`,
        );

        stressMetrics = {
          requests: 30,
          succeeded: okCount,
          wall_ms: wallMs,
          p50_ms: p50Ms,
          p95_ms: p95Ms,
          max_ms: maxMs,
          rss_mib: rssMiB,
        };

        return `30/30 HTTP 200 in ${wallMs} ms wall (p50=${p50Ms} ms, p95=${p95Ms} ms < 250 ms, max=${maxMs} ms${rssMiB ? `, VmRSS=${rssMiB} MiB` : ''})`;
      },
    );

    const totalSuiteMs = Number((performance.now() - suiteStarted).toFixed(1));
    console.log('\n======================================================================');
    console.log('FLASHARR v3.0.0 DEEP API & WEBSOCKET EVALUATION SUMMARY: 10/10 PASSED');
    console.log('======================================================================');
    console.log(
      JSON.stringify(
        {
          cold_boot_ms: coldBootMs,
          total_suite_ms: totalSuiteMs,
          four_mib_sha256: expectedFourMibSha256,
          range_segments_served: mock.stats.fourMibRangeRequests.filter((r) => r.length > 1).length,
          peak_concurrent_ranges: mock.stats.peakConcurrentFourMibRanges,
          stress_burst: stressMetrics,
        },
        null,
        2,
      ),
    );
  } finally {
    if (!childState.exited) {
      serverProc.kill('SIGTERM');
      const killDeadline = Date.now() + 4000;
      while (!childState.exited && Date.now() < killDeadline) {
        await sleep(50);
      }
      if (!childState.exited) {
        serverProc.kill('SIGKILL');
      }
    }
    await mock.close();
    rmSync(tempRoot, { recursive: true, force: true });
  }
}

main().catch((err) => {
  console.error(`\n[v3-api-evaluation] SUITE FAILED: ${err?.stack ?? err}`);
  process.exit(1);
});
