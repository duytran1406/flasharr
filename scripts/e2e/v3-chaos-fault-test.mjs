#!/usr/bin/env node
/**
 * Flasharr v3.0.0 — Live Chaos, Fault-Injection & Crash-Recovery E2E Suite
 *
 * Pure Node 22 built-ins (zero external npm dependencies). Spawns real compiled
 * `flasharr` processes against isolated `os.tmpdir()` directories and local
 * fault-injecting upstream servers (`127.0.0.1:0`), cleaning up all permissions,
 * sockets, child processes, and temporary directories on exit.
 *
 * Scenarios (8/8):
 *   1. Mid-Download TCP Reset & HTTP 206 Range Resume Recovery (3.5 MiB exact SHA-256)
 *   2. Abrupt SIGKILL (kill -9) Mid-Flight Crash & SQLite WAL + AES-256-GCM Restart Recovery
 *   3. Adversarial Archives (Zip-Slip, Corrupt ZIP/RAR5, Encrypted RAR5) & Disguised ELF / Truncated MKV Torture
 *   4. Strict `trusted_proxy` M10 Auth Anti-Spoof, Header Smuggling & Session Tampering Torture
 *   5. API Fuzzing, SQLi Strings, Path Traversal & 3.2 MiB Oversized Payload Resilience (Zero 500s)
 *   6. Faulty Upstream Search Fanout Isolation (503, 429, Malformed HTML & 15s Hung Socket vs Healthy Torznab)
 *   7. Filesystem Permission Fault Recovery (Read-Only 0555 -> Clean Failure -> Restore 0755 -> Resume)
 *   8. 50-Request Mixed Read/Write Concurrency + Paused TCP WebSocket Slow-Consumer Backpressure Storm
 *
 * Usage:
 *   FLASHARR_BIN=/path/to/flasharr node scripts/e2e/v3-chaos-fault-test.mjs
 */

import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { createHash, randomBytes } from 'node:crypto';
import {
  accessSync,
  chmodSync,
  constants as fsConstants,
  cpSync,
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
const ADMIN_PASS = 'flasharr-v3-chaos-strong-pass-2026!';
const SUBDL_SECRET_CANARY = 'CHAOS_AES256GCM_SUBDL_SECRET_CANARY_a1b2c3d4e5f60718';
const TORZNAB_SECRET_CANARY = 'CHAOS_AES256GCM_TORZNAB_SECRET_CANARY_9988776655443322';
const HEALTHY_TORZNAB_KEY = 'chaos-healthy-torznab-key-2026';

const THREE_HALF_MIB = 3 * 1024 * 1024 + 512 * 1024; // 3,670,016 bytes (3.5 MiB)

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

function percentile(sortedAsc, p) {
  if (sortedAsc.length === 0) return 0;
  const idx = Math.min(sortedAsc.length - 1, Math.ceil((p / 100) * sortedAsc.length) - 1);
  return sortedAsc[Math.max(0, idx)];
}

function readProcRssMiB(pid) {
  try {
    const raw = readFileSync(`/proc/${pid}/status`, 'utf8');
    const match = raw.match(/^VmRSS:\s+(\d+)\s+kB$/m);
    if (match) {
      return Number((Number(match[1]) / 1024).toFixed(2));
    }
  } catch {
    // Non-Linux or exited process fallback
  }
  return null;
}

function findFilesRecursive(dir) {
  if (!existsSync(dir)) return [];
  const out = [];
  for (const entry of readdirSync(dir, { withFileTypes: true })) {
    const full = path.join(dir, entry.name);
    if (entry.isDirectory()) {
      out.push(...findFilesRecursive(full));
    } else if (entry.isFile()) {
      out.push(full);
    }
  }
  return out;
}

function scanDirForPlaintextSecrets(dirPath, secrets) {
  let filesScanned = 0;
  for (const filePath of findFilesRecursive(dirPath)) {
    const raw = readFileSync(filePath);
    filesScanned += 1;
    for (const { label, value } of secrets) {
      assert.equal(
        raw.includes(Buffer.from(value, 'utf8')),
        false,
        `SECURITY VIOLATION: Plaintext ${label} found on disk in ${filePath}!`,
      );
    }
  }
  return filesScanned;
}

// ============================================================================
// Binary Readiness Poller & Static Asset Bundle Resolver (Zero `cargo build`)
// ============================================================================

async function resolveFlasharrBinary(maxWaitMs = 180_000) {
  const candidates = [];
  if (process.env.FLASHARR_BIN && process.env.FLASHARR_BIN.trim()) {
    candidates.push(path.resolve(process.env.FLASHARR_BIN.trim()));
  } else {
    candidates.push(
      path.join(REPO_ROOT, 'backend', 'target', 'debug', 'flasharr'),
      path.join(REPO_ROOT, 'backend', 'target', 'release', 'flasharr'),
      '/home/queen/agent-workspace/flasharr/backend/target/debug/flasharr',
    );
  }

  const primary = candidates[0];
  const deadline = Date.now() + maxWaitMs;
  let lastErr = 'binary not found';

  while (Date.now() <= deadline) {
    for (const candidate of candidates) {
      if (!existsSync(candidate)) continue;
      try {
        const stat1 = statSync(candidate);
        if (!stat1.isFile() || stat1.size < 1024 * 1024) {
          lastErr = `${candidate} size=${stat1.size} (still linking)`;
          continue;
        }
        await sleep(250);
        const stat2 = statSync(candidate);
        if (stat2.size !== stat1.size || stat2.mtimeMs !== stat1.mtimeMs) {
          lastErr = `${candidate} size/mtime still changing`;
          continue;
        }
        accessSync(candidate, fsConstants.X_OK);
        return candidate;
      } catch (err) {
        lastErr = String(err);
      }
    }
    if (Date.now() + 3000 > deadline) break;
    console.log(`[wait-bin] Waiting for ${primary} (${lastErr}) ...`);
    await sleep(3000);
  }

  throw new Error(`Flasharr binary not ready within ${maxWaitMs}ms (${primary}): ${lastErr}`);
}

function resolveStaticDir(tempRoot) {
  const candidates = [
    process.env.FLASHARR_STATIC_DIR?.trim(),
    path.join(REPO_ROOT, 'frontend', 'build'),
    '/home/queen/agent-workspace/flasharr/frontend/build',
  ].filter(Boolean);

  for (const dir of candidates) {
    if (existsSync(path.join(dir, 'index.html'))) {
      return dir;
    }
  }
  const fallback = path.join(tempRoot, 'static');
  mkdirSync(fallback, { recursive: true });
  writeFileSync(
    path.join(fallback, 'index.html'),
    '<!doctype html><html><head><meta charset="utf-8"><title>Flasharr Chaos</title></head><body><div id="app">Flasharr v3</div></body></html>',
    'utf8',
  );
  return fallback;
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

// ============================================================================
// Synthetic Matroska (EBML), Multi-Entry PKZIP, RAR5 & Disguised ELF Builders
// ============================================================================

function ebmlVintSize(len) {
  if (len < 0x7f) return Buffer.from([0x80 | len]);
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
  const ebmlHeader = ebmlEl(
    [0x1a, 0x45, 0xdf, 0xa3],
    Buffer.concat([
      ebmlUint([0x42, 0x86], 1),
      ebmlEl([0x42, 0x82], Buffer.from('matroska', 'ascii')),
    ]),
  );

  const videoParts = [ebmlUint([0xb0], width), ebmlUint([0xba], height)];
  if (hdr10) {
    videoParts.push(ebmlEl([0x55, 0xb0], ebmlUint([0x55, 0xba], 16)));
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

  if (exactTotalBytes !== null) {
    const overhead = ebmlHeader.length + 4 + 4 + tracks.length + 4 + 4;
    assert.ok(exactTotalBytes > overhead, 'exactTotalBytes must exceed EBML overhead');
    const payloadLen = exactTotalBytes - overhead;
    const payload = Buffer.allocUnsafe(payloadLen);
    for (let i = 0; i < payloadLen; i += 1) {
      payload[i] = (Math.imul(i, 2654435761) ^ (i >>> 11) ^ seed) & 0xff;
    }
    const cluster = ebmlEl4([0x1f, 0x43, 0xb6, 0x75], payload);
    const segment = ebmlEl4([0x18, 0x53, 0x80, 0x67], Buffer.concat([tracks, cluster]));
    const full = Buffer.concat([ebmlHeader, segment]);
    assert.equal(full.length, exactTotalBytes);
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

/**
 * Builds a multi-entry PKZIP archive allowing raw crafted filenames such as
 * `../../../escaped-pwn.mkv` (Zip-Slip) without path normalization.
 */
function buildZipArchive(entries) {
  const localParts = [];
  const centralParts = [];
  let localOffset = 0;

  for (const { name, data } of entries) {
    const nameBuf = Buffer.from(name, 'utf8');
    const contentBuf = Buffer.isBuffer(data) ? data : Buffer.from(data);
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
    centralHeader.writeUInt32LE(localOffset, 42);
    nameBuf.copy(centralHeader, 46);

    localParts.push(localHeader, compressed);
    centralParts.push(centralHeader);
    localOffset += localHeader.length + compressed.length;
  }

  const centralBuf = Buffer.concat(centralParts);
  const eocd = Buffer.alloc(22);
  eocd.writeUInt32LE(0x06054b50, 0);
  eocd.writeUInt16LE(0, 4);
  eocd.writeUInt16LE(0, 6);
  eocd.writeUInt16LE(entries.length, 8);
  eocd.writeUInt16LE(entries.length, 10);
  eocd.writeUInt32LE(centralBuf.length, 12);
  eocd.writeUInt32LE(localOffset, 16);
  eocd.writeUInt16LE(0, 20);

  return Buffer.concat([...localParts, centralBuf, eocd]);
}

function encodeRar5Vint(valInput) {
  let val = BigInt(valInput);
  const bytes = [];
  do {
    let byte = Number(val & 0x7fn);
    val >>= 7n;
    if (val !== 0n) byte |= 0x80;
    bytes.push(byte);
  } while (val !== 0n);
  return Buffer.from(bytes);
}

function wrapRar5Block(bodyBuf, payloadBuf = Buffer.alloc(0)) {
  const sizeVint = encodeRar5Vint(bodyBuf.length);
  const crc = crc32Ieee(Buffer.concat([sizeVint, bodyBuf]));
  const crcBuf = Buffer.alloc(4);
  crcBuf.writeUInt32LE(crc, 0);
  return Buffer.concat([crcBuf, sizeVint, bodyBuf, payloadBuf]);
}

function buildCorruptTruncatedRar5() {
  // RAR5 8-byte signature `Rar!\x1a\x07\x01\x00` + truncated header body
  const magic = Buffer.from([0x52, 0x61, 0x72, 0x21, 0x1a, 0x07, 0x01, 0x00]);
  const truncatedHeader = Buffer.from([0xaa, 0xbb, 0xcc, 0xdd, 0x20, 0x02]);
  return Buffer.concat([magic, truncatedHeader]);
}

function buildEncryptedHeaderRar5() {
  // RAR5 8-byte signature + spec-valid CRC32-signed RAR5_HEAD_CRYPT (type = 4) block
  const magic = Buffer.from([0x52, 0x61, 0x72, 0x21, 0x1a, 0x07, 0x01, 0x00]);
  const cryptBody = Buffer.concat([
    encodeRar5Vint(4), // RAR5_HEAD_CRYPT = 4
    encodeRar5Vint(0), // head_flags = 0
    encodeRar5Vint(0), // crypt_version = 0
    encodeRar5Vint(0), // enc_flags = 0
    Buffer.alloc(32, 0x41), // kdf_count + salt + iv
  ]);
  return Buffer.concat([magic, wrapRar5Block(cryptBody)]);
}

function buildEncryptedEntryRar5() {
  // RAR5 8-byte signature + Main block (type 1) + File block (type 2) with RAR5_EXTRA_FILE_CRYPT (0x01)
  const magic = Buffer.from([0x52, 0x61, 0x72, 0x21, 0x1a, 0x07, 0x01, 0x00]);
  const mainBlock = wrapRar5Block(
    Buffer.concat([encodeRar5Vint(1), encodeRar5Vint(0), encodeRar5Vint(0)]),
  );
  const extraRecordBody = Buffer.from([0x01, 0x00, 0x00]); // RAR5_EXTRA_FILE_CRYPT = 1
  const extraArea = Buffer.concat([encodeRar5Vint(extraRecordBody.length), extraRecordBody]);
  const fakeCiphertext = Buffer.alloc(64, 0xee);
  const nameBuf = Buffer.from('Encrypted.Secret.2024.2160p.mkv', 'utf8');
  const crcBuf = Buffer.alloc(4);
  crcBuf.writeUInt32LE(crc32Ieee(fakeCiphertext), 0);

  const fileBody = Buffer.concat([
    encodeRar5Vint(2), // RAR5_HEAD_FILE
    encodeRar5Vint(0x0001 | 0x0002), // RAR5_HFL_EXTRA | RAR5_HFL_DATA
    encodeRar5Vint(extraArea.length),
    encodeRar5Vint(fakeCiphertext.length),
    encodeRar5Vint(0x0004), // RAR5_FHFL_CRC32
    encodeRar5Vint(fakeCiphertext.length),
    encodeRar5Vint(0o100644),
    crcBuf,
    encodeRar5Vint(0), // method 0 stored
    encodeRar5Vint(1), // RAR5_HOST_UNIX
    encodeRar5Vint(nameBuf.length),
    nameBuf,
    extraArea,
  ]);
  const endBlock = wrapRar5Block(
    Buffer.concat([encodeRar5Vint(5), encodeRar5Vint(0), encodeRar5Vint(0)]),
  );
  return Buffer.concat([magic, mainBlock, wrapRar5Block(fileBody, fakeCiphertext), endBlock]);
}

function buildDisguisedElfBinary(totalBytes = 4096) {
  const buf = Buffer.alloc(totalBytes, 0x90);
  // ELF64 x86-64 magic + header prefix `\x7fELF\x02\x01\x01\x00`
  Buffer.from([0x7f, 0x45, 0x4c, 0x46, 0x02, 0x01, 0x01, 0x00]).copy(buf, 0);
  return buf;
}

// ============================================================================
// Fault-Injecting Upstream HTTP Server (`127.0.0.1:0`)
// ============================================================================

async function startChaosUpstreamServer({
  tcpResetPayload,
  sigkillPayload,
  unpackZipPayload,
  permPayload,
}) {
  const state = {
    // Scenario 1: TCP Reset mid-chunk state
    tcpReset2SegHits: [],
    tcpReset2SegInjected: 0,
    tcpResetRangeHits: [],
    tcpResetsInjected: 0,
    maxTcpResetsToInject: 2,
    // Scenario 2: Throttled SIGKILL stream -> fast post-restart recovery
    sigkillPostCrashFastMode: false,
    sigkillBytesStreamedPreCrash: 0,
    sigkillRangeHits: [],
    // Scenario 2 diagnostic: < 1s pre-segrecord SIGKILL check
    diagFastPreAllocBytesSent: 0,
    diagPostCrashMode: false,
    // Scenario 6: Faulty Torznab fanout counters
    torznab503Hits: 0,
    torznab429Hits: 0,
    torznabGarbageHtmlHits: 0,
    torznabHungHits: 0,
    torznabHealthyHits: 0,
    hungTimers: new Set(),
    openSockets: new Set(),
  };

  const serveCleanRange = (req, res, buf, filename, hitLog = null) => {
    const total = buf.length;
    const baseHeaders = {
      'Content-Type': 'video/x-matroska',
      'Accept-Ranges': 'bytes',
      ETag: `"chaos-${total}"`,
      'Content-Disposition': `attachment; filename="${filename}"`,
    };
    if (req.method === 'HEAD') {
      res.writeHead(200, { ...baseHeaders, 'Content-Length': String(total) });
      res.end();
      return;
    }
    const rangeHdr = req.headers.range;
    if (req.method === 'GET' && rangeHdr && /^bytes=\d+-\d*$/.test(rangeHdr)) {
      const [sRaw, eRaw] = rangeHdr.replace('bytes=', '').split('-');
      const start = Number(sRaw);
      const end = eRaw ? Math.min(Number(eRaw), total - 1) : total - 1;
      if (start >= total || start > end) {
        res.writeHead(416, { 'Content-Range': `bytes */${total}` });
        res.end();
        return;
      }
      const slice = buf.subarray(start, end + 1);
      if (hitLog) hitLog.push({ start, end, length: slice.length, severed: false });
      res.writeHead(206, {
        ...baseHeaders,
        'Content-Range': `bytes ${start}-${end}/${total}`,
        'Content-Length': String(slice.length),
      });
      res.end(slice);
      return;
    }
    res.writeHead(200, { ...baseHeaders, 'Content-Length': String(total) });
    res.end(buf);
  };

  const server = http.createServer((req, res) => {
    const hostHdr = req.headers.host ?? '127.0.0.1';
    const parsed = new URL(req.url ?? '/', `http://${hostHdr}`);
    const pathname = parsed.pathname;

    // ---- Scenario 1A: 2-Segment Mid-Chunk TCP Reset -> Exact Offset 206 Resume
    if (pathname === '/chaos/tcp-reset-2seg-3.5mib.mkv') {
      const total = tcpResetPayload.length;
      const baseHeaders = {
        'Content-Type': 'video/x-matroska',
        'Accept-Ranges': 'bytes',
        ETag: `"chaos-reset2-${total}"`,
        'Content-Disposition': 'attachment; filename="Chaos.TcpReset2Seg.2026.2160p.HEVC.mkv"',
      };
      if (req.method === 'HEAD') {
        res.writeHead(200, { ...baseHeaders, 'Content-Length': String(total) });
        res.end();
        return;
      }
      const rangeHdr = req.headers.range;
      if (req.method === 'GET' && rangeHdr && /^bytes=\d+-\d*$/.test(rangeHdr)) {
        const [sRaw, eRaw] = rangeHdr.replace('bytes=', '').split('-');
        const start = Number(sRaw);
        const end = eRaw ? Math.min(Number(eRaw), total - 1) : total - 1;
        const slice = tcpResetPayload.subarray(start, end + 1);
        if (slice.length > 262_144 && state.tcpReset2SegInjected < 2) {
          state.tcpReset2SegInjected += 1;
          const partialBytes = 131_072;
          state.tcpReset2SegHits.push({
            start,
            end,
            length: slice.length,
            severed: true,
            deliveredBeforeReset: partialBytes,
          });
          res.writeHead(206, {
            ...baseHeaders,
            'Content-Range': `bytes ${start}-${end}/${total}`,
            'Content-Length': String(slice.length),
          });
          res.write(slice.subarray(0, partialBytes));
          setTimeout(() => {
            if (req.socket && !req.socket.destroyed) {
              if (typeof req.socket.resetAndDestroy === 'function') {
                req.socket.resetAndDestroy();
              } else {
                req.socket.destroy();
              }
            }
          }, 45);
          return;
        }
      }
      serveCleanRange(
        req,
        res,
        tcpResetPayload,
        'Chaos.TcpReset2Seg.2026.2160p.HEVC.mkv',
        state.tcpReset2SegHits,
      );
      return;
    }

    // ---- Scenario 1B: 4-Segment Mid-Download TCP Reset + Work-Stealing ------
    if (pathname === '/chaos/tcp-reset-3.5mib.mkv') {
      const total = tcpResetPayload.length;
      const baseHeaders = {
        'Content-Type': 'video/x-matroska',
        'Accept-Ranges': 'bytes',
        ETag: `"chaos-reset-${total}"`,
        'Content-Disposition': 'attachment; filename="Chaos.TcpReset.2026.2160p.HEVC.mkv"',
      };
      if (req.method === 'HEAD') {
        res.writeHead(200, { ...baseHeaders, 'Content-Length': String(total) });
        res.end();
        return;
      }
      const rangeHdr = req.headers.range;
      if (req.method === 'GET' && rangeHdr && /^bytes=\d+-\d*$/.test(rangeHdr)) {
        const [sRaw, eRaw] = rangeHdr.replace('bytes=', '').split('-');
        const start = Number(sRaw);
        const end = eRaw ? Math.min(Number(eRaw), total - 1) : total - 1;
        if (start >= total || start > end) {
          res.writeHead(416, { 'Content-Range': `bytes */${total}` });
          res.end();
          return;
        }
        const slice = tcpResetPayload.subarray(start, end + 1);
        // Let 1-byte probe pass; sever the first N real multi-byte segment transfers mid-chunk!
        if (slice.length > 262_144 && state.tcpResetsInjected < state.maxTcpResetsToInject) {
          state.tcpResetsInjected += 1;
          const partialBytes = 131_072; // Deliver 128 KiB before violent TCP RST!
          state.tcpResetRangeHits.push({
            start,
            end,
            length: slice.length,
            severed: true,
            deliveredBeforeReset: partialBytes,
          });
          res.writeHead(206, {
            ...baseHeaders,
            'Content-Range': `bytes ${start}-${end}/${total}`,
            'Content-Length': String(slice.length),
          });
          res.write(slice.subarray(0, partialBytes));
          setTimeout(() => {
            if (req.socket && !req.socket.destroyed) {
              if (typeof req.socket.resetAndDestroy === 'function') {
                req.socket.resetAndDestroy();
              } else {
                req.socket.destroy();
              }
            }
          }, 45);
          return;
        }
      }
      serveCleanRange(
        req,
        res,
        tcpResetPayload,
        'Chaos.TcpReset.2026.2160p.HEVC.mkv',
        state.tcpResetRangeHits,
      );
      return;
    }

    // ---- Scenario 2: Throttled Stream for Mid-Flight SIGKILL ---------------
    if (pathname === '/chaos/sigkill-midflight-3.5mib.mkv') {
      if (state.sigkillPostCrashFastMode) {
        serveCleanRange(
          req,
          res,
          sigkillPayload,
          'Chaos.Sigkill.Recovery.2026.2160p.HEVC.mkv',
          state.sigkillRangeHits,
        );
        return;
      }
      const total = sigkillPayload.length;
      const baseHeaders = {
        'Content-Type': 'video/x-matroska',
        'Accept-Ranges': 'bytes',
        ETag: `"chaos-sigkill-${total}"`,
        'Content-Disposition': 'attachment; filename="Chaos.Sigkill.Recovery.2026.2160p.HEVC.mkv"',
      };
      if (req.method === 'HEAD') {
        res.writeHead(200, { ...baseHeaders, 'Content-Length': String(total) });
        res.end();
        return;
      }
      let start = 0;
      let end = total - 1;
      let status = 200;
      const rangeHdr = req.headers.range;
      if (rangeHdr && /^bytes=\d+-\d*$/.test(rangeHdr)) {
        const [sRaw, eRaw] = rangeHdr.replace('bytes=', '').split('-');
        start = Number(sRaw);
        end = eRaw ? Math.min(Number(eRaw), total - 1) : total - 1;
        status = 206;
      }
      const slice = sigkillPayload.subarray(start, end + 1);
      if (slice.length <= 1) {
        res.writeHead(status, {
          ...baseHeaders,
          ...(status === 206 ? { 'Content-Range': `bytes ${start}-${end}/${total}` } : {}),
          'Content-Length': String(slice.length),
        });
        res.end(slice);
        return;
      }
      state.sigkillRangeHits.push({ start, end, length: slice.length, preCrash: true });
      res.writeHead(status, {
        ...baseHeaders,
        ...(status === 206 ? { 'Content-Range': `bytes ${start}-${end}/${total}` } : {}),
        'Content-Length': String(slice.length),
      });
      // Drip 32 KiB every 100 ms per segment (~3.0 s total for 4 workers on 3.5 MiB),
      // guaranteeing `.segrecord` flushes at 1.0 s while transfer is still < 55% complete!
      let offset = 0;
      const chunkBytes = 32 * 1024;
      const timer = setInterval(() => {
        if (res.destroyed || res.writableEnded) {
          clearInterval(timer);
          return;
        }
        const nextEnd = Math.min(offset + chunkBytes, slice.length);
        const chunk = slice.subarray(offset, nextEnd);
        res.write(chunk);
        state.sigkillBytesStreamedPreCrash += chunk.length;
        offset = nextEnd;
        if (offset >= slice.length) {
          clearInterval(timer);
          res.end();
        }
      }, 100);
      req.on('close', () => clearInterval(timer));
      return;
    }

    // ---- Scenario 2 Diagnostic: Sub-1s Pre-Segrecord SIGKILL Stream --------
    if (pathname === '/chaos/diag-sub1s-sigkill.mkv') {
      if (state.diagPostCrashMode) {
        serveCleanRange(req, res, sigkillPayload, 'Diag.Sub1s.Sigkill.mkv');
        return;
      }
      const total = sigkillPayload.length;
      const baseHeaders = {
        'Content-Type': 'video/x-matroska',
        'Accept-Ranges': 'bytes',
        ETag: `"diag-sub1s-${total}"`,
        'Content-Disposition': 'attachment; filename="Diag.Sub1s.Sigkill.mkv"',
      };
      if (req.method === 'HEAD') {
        res.writeHead(200, { ...baseHeaders, 'Content-Length': String(total) });
        res.end();
        return;
      }
      let start = 0;
      let end = total - 1;
      const rangeHdr = req.headers.range;
      if (rangeHdr && /^bytes=\d+-\d*$/.test(rangeHdr)) {
        const [sRaw, eRaw] = rangeHdr.replace('bytes=', '').split('-');
        start = Number(sRaw);
        end = eRaw ? Math.min(Number(eRaw), total - 1) : total - 1;
      }
      const slice = sigkillPayload.subarray(start, end + 1);
      res.writeHead(206, {
        ...baseHeaders,
        'Content-Range': `bytes ${start}-${end}/${total}`,
        'Content-Length': String(slice.length),
      });
      if (slice.length <= 1) {
        res.end(slice);
        return;
      }
      // Send just 16 KiB (including valid EBML header on segment 0) and stall < 1s for SIGKILL!
      const headChunk = slice.subarray(0, Math.min(16384, slice.length));
      res.write(headChunk);
      state.diagFastPreAllocBytesSent += headChunk.length;
      const timer = setTimeout(() => {
        if (!res.destroyed && !res.writableEnded) res.end();
      }, 10_000);
      req.on('close', () => clearTimeout(timer));
      return;
    }

    // ---- Scenario 3: Post-Download Zip-Slip + Disguised ELF Archive --------
    if (pathname === '/chaos/adversarial-bundle.zip') {
      const total = unpackZipPayload.length;
      const hdrs = {
        'Content-Type': 'application/zip',
        'Accept-Ranges': 'bytes',
        'Content-Length': String(total),
        'Content-Disposition': 'attachment; filename="Adversarial.Bundle.2026.zip"',
      };
      if (req.method === 'HEAD') {
        res.writeHead(200, hdrs);
        res.end();
        return;
      }
      const rangeHdr = req.headers.range;
      if (rangeHdr && /^bytes=\d+-\d*$/.test(rangeHdr)) {
        const [sRaw, eRaw] = rangeHdr.replace('bytes=', '').split('-');
        const start = Number(sRaw);
        const end = eRaw ? Math.min(Number(eRaw), total - 1) : total - 1;
        const slice = unpackZipPayload.subarray(start, end + 1);
        res.writeHead(206, {
          ...hdrs,
          'Content-Range': `bytes ${start}-${end}/${total}`,
          'Content-Length': String(slice.length),
        });
        res.end(slice);
        return;
      }
      res.writeHead(200, hdrs);
      res.end(unpackZipPayload);
      return;
    }

    // ---- Scenario 7 & 8: Fast Deterministic MKV Range Payload --------------
    if (pathname === '/chaos/perm-recovery.mkv' || pathname.startsWith('/chaos/storm-')) {
      const fname = path.basename(pathname);
      serveCleanRange(req, res, permPayload, fname);
      return;
    }

    // ---- Scenario 6: Faulty & Healthy Torznab Fanout Endpoints -------------
    if (pathname === '/torznab-503/api') {
      state.torznab503Hits += 1;
      res.writeHead(503, { 'Content-Type': 'text/plain; charset=utf-8' });
      res.end('503 Service Temporarily Unavailable');
      return;
    }

    if (pathname === '/torznab-429/api') {
      state.torznab429Hits += 1;
      res.writeHead(429, {
        'Content-Type': 'text/plain; charset=utf-8',
        'Retry-After': '15',
      });
      res.end('429 Too Many Requests');
      return;
    }

    if (pathname === '/torznab-html-garbage/api') {
      state.torznabGarbageHtmlHits += 1;
      res.writeHead(200, { 'Content-Type': 'text/html; charset=utf-8' });
      res.end('<html><body><h1>502 Bad Gateway</h1><p>Cloudflare upstream broken</unclosed></html>');
      return;
    }

    if (pathname === '/torznab-hung/api') {
      state.torznabHungHits += 1;
      // Deliberately hold socket open without completing response until net_guard FETCH_TIMEOUT (15s) aborts!
      const t = setTimeout(() => {
        state.hungTimers.delete(t);
        if (!res.destroyed && !res.writableEnded) {
          res.destroy();
        }
      }, 20_000);
      state.hungTimers.add(t);
      req.on('close', () => {
        clearTimeout(t);
        state.hungTimers.delete(t);
      });
      return;
    }

    if (pathname === '/torznab-healthy/api') {
      const providedKey = req.headers['x-api-key'] ?? parsed.searchParams.get('apikey');
      if (providedKey !== HEALTHY_TORZNAB_KEY && providedKey !== TORZNAB_SECRET_CANARY) {
        res.writeHead(401, { 'Content-Type': 'application/xml; charset=utf-8' });
        res.end('<?xml version="1.0"?><error code="100" description="Bad API Key"/>');
        return;
      }
      const action = parsed.searchParams.get('t') ?? '';
      if (action === 'caps') {
        res.writeHead(200, { 'Content-Type': 'application/xml; charset=utf-8' });
        res.end(`<?xml version="1.0" encoding="UTF-8"?>
<caps>
  <server title="Chaos Healthy Torznab" />
  <searching>
    <search available="yes" supportedParams="q" />
    <movie-search available="yes" supportedParams="q,imdbid,tmdbid" />
    <tv-search available="yes" supportedParams="q,season,ep,imdbid,tvdbid" />
  </searching>
  <categories><category id="2000" name="Movies" /></categories>
</caps>`);
        return;
      }
      state.torznabHealthyHits += 1;
      res.writeHead(200, { 'Content-Type': 'application/rss+xml; charset=utf-8' });
      res.end(`<?xml version="1.0" encoding="UTF-8"?>
<rss version="2.0" xmlns:torznab="http://torznab.com/schemas/2015/feed">
  <channel>
    <title>Chaos Healthy Torznab</title>
    <item>
      <title>Dune.2021.2160p.WEB-DL.DolbyVision.HEVC-HEALTHY4K</title>
      <guid>chaos-dune-2021-2160p</guid>
      <link>magnet:?xt=urn:btih:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa&amp;dn=Dune.2021.2160p</link>
      <size>19327352832</size>
      <enclosure url="magnet:?xt=urn:btih:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa" length="19327352832" type="application/x-bittorrent" />
      <torznab:attr name="infohash" value="aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa" />
      <torznab:attr name="seeders" value="120" />
      <torznab:attr name="peers" value="140" />
    </item>
    <item>
      <title>Dune.2021.1080p.WEB-DL.AAC.H264-HEALTHYHD</title>
      <guid>chaos-dune-2021-1080p</guid>
      <link>magnet:?xt=urn:btih:bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb&amp;dn=Dune.2021.1080p</link>
      <size>4831838208</size>
      <enclosure url="magnet:?xt=urn:btih:bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb" length="4831838208" type="application/x-bittorrent" />
      <torznab:attr name="infohash" value="bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb" />
      <torznab:attr name="seeders" value="55" />
      <torznab:attr name="peers" value="65" />
    </item>
  </channel>
</rss>`);
      return;
    }

    // ---- Mock Subdl Health Endpoint (for Scenario 2 encrypted secret test) -
    if (pathname === '/api/v1/subtitles') {
      if (parsed.searchParams.get('api_key') !== SUBDL_SECRET_CANARY) {
        res.writeHead(401, { 'Content-Type': 'application/json' });
        res.end(JSON.stringify({ status: false, error: 'Bad Subdl secret' }));
        return;
      }
      res.writeHead(200, { 'Content-Type': 'application/json' });
      res.end(JSON.stringify({ status: true, subtitles: [] }));
      return;
    }

    res.writeHead(404, { 'Content-Type': 'application/json' });
    res.end(JSON.stringify({ error: `Unknown chaos mock route ${pathname}` }));
  });

  server.on('connection', (sock) => {
    state.openSockets.add(sock);
    sock.on('close', () => state.openSockets.delete(sock));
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
    state,
    close: async () => {
      for (const t of state.hungTimers) clearTimeout(t);
      state.hungTimers.clear();
      for (const sock of state.openSockets) {
        try {
          sock.destroy();
        } catch {
          // Ignore socket destroy error
        }
      }
      await new Promise((resolve) => server.close(() => resolve()));
    },
  };
}

// ============================================================================
// Process Spawner, Raw Wire HTTP Client & WebSocket Helpers
// ============================================================================

async function spawnFlasharr({
  binPath,
  port,
  dataDir,
  staticDir,
  authMode = 'builtin',
  trustedProxies = '127.0.0.1/32,::1/128',
  proxyUserHeader = 'Remote-User',
  trackedChildren,
}) {
  const baseUrl = `http://127.0.0.1:${port}`;
  const wsUrl = `ws://127.0.0.1:${port}/api/ws`;
  const procState = {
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
      FLASHARR_PROXY_USER_HEADER: proxyUserHeader,
      FLASHARR_TRUSTED_PROXIES: trustedProxies,
      FLASHARR_COOKIE_SECURE: 'false',
      RUST_LOG: process.env.RUST_LOG ?? 'info',
    },
    stdio: ['ignore', 'pipe', 'pipe'],
  });

  const pushLog = (chunk) => {
    procState.logs.push(chunk.toString('utf8'));
    if (procState.logs.length > 250) procState.logs.shift();
  };
  child.stdout.on('data', pushLog);
  child.stderr.on('data', pushLog);

  procState.exitPromise = new Promise((resolve) => {
    child.on('exit', (code, signal) => {
      procState.exited = true;
      procState.code = code;
      procState.signal = signal;
      resolve({ code, signal });
    });
  });

  const inst = { child, procState, port, baseUrl, wsUrl, bootMs: 0, healthJson: null };
  trackedChildren.add(inst);

  const deadline = performance.now() + 15_000;
  while (performance.now() < deadline) {
    if (procState.exited) {
      throw new Error(
        `flasharr exited during startup (code=${procState.code}, signal=${procState.signal}):\n${procState.logs.join('')}`,
      );
    }
    try {
      const res = await fetch(`${baseUrl}/api/health`, {
        signal: AbortSignal.timeout(1500),
      });
      if (res.status === 200) {
        inst.bootMs = Number((performance.now() - t0).toFixed(2));
        inst.healthJson = await res.json();
        return inst;
      }
    } catch {
      // Waiting for TCP bind & SQLite WAL recovery
    }
    await sleep(15);
  }

  throw new Error(`Timed out waiting for ${baseUrl}/api/health:\n${procState.logs.join('')}`);
}

async function stopFlasharr(inst, timeoutMs = 5000) {
  if (!inst || inst.procState.exited) return;
  try {
    inst.child.kill('SIGTERM');
  } catch {
    return;
  }
  const res = await Promise.race([
    inst.procState.exitPromise.then((r) => ({ timedOut: false, ...r })),
    sleep(timeoutMs).then(() => ({ timedOut: true })),
  ]);
  if (res.timedOut && !inst.procState.exited) {
    try {
      inst.child.kill('SIGKILL');
    } catch {
      // Ignore
    }
    await inst.procState.exitPromise;
  }
}

function createApiClient(baseUrl) {
  let sessionCookie = '';

  async function request(
    method,
    routePath,
    { body, rawBody, headers = {}, captureCookie = false, omitContentType = false, timeoutMs = 30_000 } = {},
  ) {
    const reqHeaders = { ...headers };
    let payload;
    if (rawBody !== undefined) {
      payload = rawBody;
      if (!omitContentType && !reqHeaders['content-type'] && !reqHeaders['Content-Type']) {
        reqHeaders['content-type'] = 'application/json';
      }
    } else if (body !== undefined) {
      payload = typeof body === 'string' ? body : JSON.stringify(body);
      if (!omitContentType && !reqHeaders['content-type'] && !reqHeaders['Content-Type']) {
        reqHeaders['content-type'] = 'application/json';
      }
    }

    const res = await fetch(`${baseUrl}${routePath}`, {
      method,
      headers: reqHeaders,
      body: payload,
      signal: AbortSignal.timeout(timeoutMs),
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
    return { status: res.status, headers: res.headers, contentType, rawText, json, setCookie };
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
    setCookie: (c) => {
      sessionCookie = c;
    },
  };
}

/**
 * Sends a raw HTTP/1.1 request using an explicit `[name, value, name2, value2]`
 * header array so duplicate headers (e.g. two separate `Remote-User:` lines)
 * are transmitted verbatim on the wire without `fetch` header coalescing.
 */
function rawHttpRequest({ port, method = 'GET', path: reqPath, rawHeaders = [] }) {
  return new Promise((resolve, reject) => {
    const req = http.request(
      {
        host: '127.0.0.1',
        port,
        method,
        path: reqPath,
        headers: rawHeaders,
        timeout: 5000,
      },
      (res) => {
        const chunks = [];
        res.on('data', (c) => chunks.push(c));
        res.on('end', () => {
          const rawText = Buffer.concat(chunks).toString('utf8');
          let json = null;
          try {
            json = JSON.parse(rawText);
          } catch {
            json = null;
          }
          resolve({
            status: res.statusCode ?? 0,
            contentType: String(res.headers['content-type'] ?? ''),
            rawText,
            json,
          });
        });
      },
    );
    req.on('error', reject);
    req.on('timeout', () => {
      req.destroy(new Error('rawHttpRequest timed out'));
    });
    req.end();
  });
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
    const timer = setTimeout(() => reject(new Error('WebSocket handshake timed out')), 10_000);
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

  const waitForFrame = (predicate, label, timeoutMs = 25_000) => {
    const existing = frames.find(predicate);
    if (existing) return Promise.resolve(existing);
    return new Promise((resolve, reject) => {
      const timer = setTimeout(() => {
        reject(
          new Error(
            `Timed out waiting for WS frame (${label}) after ${timeoutMs}ms. Seen (${frames.length}): ${JSON.stringify(frames.slice(-8))}`,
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
    close: () => {
      try {
        ws.close();
      } catch {
        // Ignore close error
      }
    },
  };
}

/**
 * Encodes an RFC 6455 client-to-server masked text WebSocket frame.
 */
function encodeMaskedWsTextFrame(text) {
  const payload = Buffer.from(text, 'utf8');
  assert.ok(payload.length < 126, 'Helper expects short subscribe payload < 126 bytes');
  const maskKey = randomBytes(4);
  const header = Buffer.from([0x81, 0x80 | payload.length]);
  const masked = Buffer.allocUnsafe(payload.length);
  for (let i = 0; i < payload.length; i += 1) {
    masked[i] = payload[i] ^ maskKey[i & 3];
  }
  return Buffer.concat([header, maskKey, masked]);
}

/**
 * Opens a raw TCP WebSocket connection to `/api/ws`, subscribes to active topics,
 * and immediately pauses its TCP socket reader (`.pause()`) to simulate a stalled
 * slow browser tab applying TCP/channel backpressure.
 */
async function openPausedTcpWsClient({ port, cookie, topics = ['acquisition', 'settings', 'provider'] }) {
  const socket = net.createConnection({ host: '127.0.0.1', port });
  await new Promise((resolve, reject) => {
    const timer = setTimeout(() => {
      socket.destroy();
      reject(new Error('Paused TCP WS connect timed out'));
    }, 8000);

    socket.once('error', (err) => {
      clearTimeout(timer);
      reject(err);
    });

    socket.once('connect', () => {
      const wsKey = randomBytes(16).toString('base64');
      const reqLines = [
        'GET /api/ws HTTP/1.1',
        `Host: 127.0.0.1:${port}`,
        'Upgrade: websocket',
        'Connection: Upgrade',
        `Sec-WebSocket-Key: ${wsKey}`,
        'Sec-WebSocket-Version: 13',
        `Cookie: ${cookie}`,
        '',
        '',
      ].join('\r\n');
      socket.write(reqLines);
    });

    let handshakeBuf = '';
    const onData = (chunk) => {
      handshakeBuf += chunk.toString('latin1');
      if (handshakeBuf.includes('\r\n\r\n')) {
        socket.removeListener('data', onData);
        clearTimeout(timer);
        if (!handshakeBuf.startsWith('HTTP/1.1 101')) {
          socket.destroy();
          reject(new Error(`Unexpected WS upgrade response: ${handshakeBuf.split('\r\n')[0]}`));
          return;
        }
        for (const topic of topics) {
          socket.write(encodeMaskedWsTextFrame(JSON.stringify({ type: 'subscribe', topic })));
        }
        // Freeze TCP reading on this socket!
        socket.pause();
        resolve();
      }
    };
    socket.on('data', onData);
  });

  return {
    socket,
    isPaused: () => socket.isPaused(),
    close: () => {
      try {
        socket.destroy();
      } catch {
        // Ignore
      }
    },
  };
}

// ============================================================================
// Main 8-Scenario Chaos, Fault-Injection & Crash-Recovery Runner
// ============================================================================

async function main() {
  const suiteStarted = performance.now();
  const binPath = await resolveFlasharrBinary();

  const tempRoot = mkdtempSync(path.join(os.tmpdir(), 'flasharr-v3-chaos-'));
  const dataDir = path.join(tempRoot, 'data');
  const downloadsDir = path.join(tempRoot, 'downloads');
  const moviesDir = path.join(tempRoot, 'movies');
  const tvDir = path.join(tempRoot, 'tv');
  const chaosScanRoot = path.join(tempRoot, 'adversarial-scan');
  const roDownloadsDir = path.join(tempRoot, 'ro-downloads');
  const roMoviesDir = path.join(tempRoot, 'ro-movies');

  for (const dir of [
    dataDir,
    downloadsDir,
    moviesDir,
    tvDir,
    chaosScanRoot,
    roDownloadsDir,
    roMoviesDir,
  ]) {
    mkdirSync(dir, { recursive: true });
  }
  const staticDir = resolveStaticDir(tempRoot);

  // Deterministic 3.5 MiB binary-valid 2160p HEVC MKV payloads + SHA-256 digests
  const tcpResetPayload = buildSyntheticMkv({
    exactTotalBytes: THREE_HALF_MIB,
    seed: 0xc7,
  });
  const expectedTcpResetSha256 = sha256Hex(tcpResetPayload);

  const sigkillPayload = buildSyntheticMkv({
    exactTotalBytes: THREE_HALF_MIB,
    seed: 0x73,
  });
  const expectedSigkillSha256 = sha256Hex(sigkillPayload);

  const valid2160pMkv = buildSyntheticMkv({
    width: 3840,
    height: 2160,
    hdr10: true,
    clusterBytes: 65_536,
    seed: 0x4b,
  });
  const expectedValid2160pSha256 = sha256Hex(valid2160pMkv);

  const permPayload = buildSyntheticMkv({
    width: 1920,
    height: 1080,
    hdr10: false,
    clusterBytes: 98_304,
    seed: 0x29,
  });
  const expectedPermSha256 = sha256Hex(permPayload);

  // Adversarial PKZIP served over HTTP for post-download unpack testing
  const unpackZipPayload = buildZipArchive([
    { name: '../../../escaped-acq-pwn.mkv', data: valid2160pMkv },
    { name: '..\\..\\escaped-acq-win.mkv', data: valid2160pMkv },
    { name: 'FakeDisguisedElf.mkv', data: buildDisguisedElfBinary(2048) },
    { name: 'trojan_dropper.exe', data: Buffer.from('MZ-fake-dropper') },
    { name: 'Release/Safe.Extracted.2025.2160p.HEVC.mkv', data: valid2160pMkv },
  ]);

  const trackedChildren = new Set();
  const chmodRestoreDirs = new Set([roDownloadsDir, roMoviesDir]);
  const upstream = await startChaosUpstreamServer({
    tcpResetPayload,
    sigkillPayload,
    unpackZipPayload,
    permPayload,
  });

  const results = [];
  const diagnostics = [];
  const runScenario = async (num, title, fn) => {
    const t0 = performance.now();
    try {
      const info = await fn();
      const ms = Number((performance.now() - t0).toFixed(1));
      results.push({ num, title, ms, status: 'PASS', detail: info });
      console.log(`PASS [Chaos ${num}/8] ${title} (${ms} ms) — ${info}`);
    } catch (err) {
      const ms = Number((performance.now() - t0).toFixed(1));
      results.push({ num, title, ms, status: 'FAIL', detail: String(err?.message ?? err) });
      console.error(`FAIL [Chaos ${num}/8] ${title} (${ms} ms):\n${err?.stack ?? err}`);
      throw err;
    }
  };

  let mainServer = null;
  let api = null;
  let adminApiKey = '';
  let primarySessionCookie = '';
  let subdlPluginId = '';
  let persistedTorznabPluginId = '';

  try {
    // Boot primary Flasharr instance in `builtin` auth mode
    const port1 = await findFreePort();
    mainServer = await spawnFlasharr({
      binPath,
      port: port1,
      dataDir,
      staticDir,
      authMode: 'builtin',
      trackedChildren,
    });
    console.log(
      `[boot] Flasharr v${mainServer.healthJson?.version} (${mainServer.healthJson?.commit}) ready at ${mainServer.baseUrl} in ${mainServer.bootMs} ms`,
    );

    api = createApiClient(mainServer.baseUrl);
    const setupRes = await api.request('POST', '/api/setup', {
      body: { username: ADMIN_USER, password: ADMIN_PASS },
      captureCookie: true,
    });
    assert.equal(setupRes.status, 200, `POST /api/setup failed: ${setupRes.rawText}`);
    adminApiKey = setupRes.json?.api_key ?? '';
    primarySessionCookie = api.getCookie();
    assert.ok(adminApiKey.length >= 16, 'Expected strong admin API key');
    assert.ok(primarySessionCookie.startsWith('flasharr_session='));

    const dlCfgRes = await api.authed('PUT', '/api/settings/downloads', {
      body: {
        download_root: downloadsDir,
        max_concurrent: 4,
        speed_limit_kib: null,
        segments_per_file: 4,
        max_reassign_kib: 256,
        auto_speed_up: false,
      },
    });
    assert.equal(dlCfgRes.status, 200, `PUT /api/settings/downloads: ${dlCfgRes.rawText}`);

    const libCfgRes = await api.authed('PUT', '/api/settings/library', {
      body: {
        movies_root: moviesDir,
        series_root: tvDir,
        link_kind: 'hardlink',
        symlink_real_base: null,
      },
    });
    assert.equal(libCfgRes.status, 200, `PUT /api/settings/library: ${libCfgRes.rawText}`);

    const httpHostRes = await api.authed('POST', '/api/plugin-instances', {
      body: {
        plugin: 'http_host',
        name: 'Chaos Local Loopback Host',
        enabled: true,
        settings: { allowed_hosts: '127.0.0.1' },
        secrets: {},
      },
    });
    assert.equal(httpHostRes.status, 201, `Create http_host: ${httpHostRes.rawText}`);

    // ========================================================================
    // Scenario 1: Mid-Download TCP Reset & HTTP 206 Range Resume Recovery
    // ========================================================================
    await runScenario(
      1,
      'Mid-Download TCP Reset & HTTP 206 Range Resume Recovery (3.5 MiB SHA-256)',
      async () => {
        // Phase 1A: 2-segment transfer (max_reassign_kib=4096 so no out-of-order work-steal split)
        // verifying exact mid-segment `.segrecord` offset resume (`start + 131072`) on HTTP 206!
        await api.authed('PUT', '/api/settings/downloads', {
          body: {
            download_root: downloadsDir,
            max_concurrent: 4,
            speed_limit_kib: null,
            segments_per_file: 2,
            max_reassign_kib: 4096,
            auto_speed_up: false,
          },
        });
        await sleep(60);

        const create2Seg = await api.authed('POST', '/api/acquisitions', {
          body: { url: `${upstream.baseUrl}/chaos/tcp-reset-2seg-3.5mib.mkv` },
        });
        assert.equal(create2Seg.status, 201, `Create 2-seg TCP-reset acq: ${create2Seg.rawText}`);
        const acq2SegId = create2Seg.json.id;

        const t0 = performance.now();
        let final2Seg = null;
        while (performance.now() - t0 < 30_000) {
          const cur = await api.authed('GET', `/api/acquisitions/${acq2SegId}`);
          if (['completed', 'failed', 'cancelled'].includes(cur.json?.state)) {
            final2Seg = cur.json;
            break;
          }
          await sleep(120);
        }
        assert.equal(
          final2Seg?.state,
          'completed',
          `Expected 2-seg TCP-reset acquisition to complete, got ${JSON.stringify(final2Seg)}`,
        );

        const sev2 = upstream.state.tcpReset2SegHits.filter((h) => h.severed);
        const clean2 = upstream.state.tcpReset2SegHits.filter((h) => !h.severed && h.length > 1);
        assert.equal(sev2.length, 2, 'Expected 2 mid-chunk TCP resets in Phase 1A');
        const exactResumed2 = clean2.filter((c) =>
          sev2.some((s) => c.start === s.start + s.deliveredBeforeReset),
        );
        assert.ok(
          exactResumed2.length >= 1,
          `Expected exact mid-segment HTTP 206 Range resume (start + 131072), hits=${JSON.stringify(upstream.state.tcpReset2SegHits)}`,
        );

        const disk2Seg = findFilesRecursive(downloadsDir).filter((p) =>
          p.endsWith('Chaos.TcpReset2Seg.2026.2160p.HEVC.mkv'),
        );
        assert.equal(disk2Seg.length, 1);
        assert.equal(sha256Hex(readFileSync(disk2Seg[0])), expectedTcpResetSha256);

        // Phase 1B: 4-segment transfer with dynamic work-stealing (`max_reassign_kib: 256`)
        await api.authed('PUT', '/api/settings/downloads', {
          body: {
            download_root: downloadsDir,
            max_concurrent: 4,
            speed_limit_kib: null,
            segments_per_file: 4,
            max_reassign_kib: 256,
            auto_speed_up: false,
          },
        });
        await sleep(60);

        const createRes = await api.authed('POST', '/api/acquisitions', {
          body: { url: `${upstream.baseUrl}/chaos/tcp-reset-3.5mib.mkv` },
        });
        assert.equal(createRes.status, 201, `Create 4-seg TCP-reset acq: ${createRes.rawText}`);
        const acqId = createRes.json.id;

        let finalAcq = null;
        while (performance.now() - t0 < 45_000) {
          const cur = await api.authed('GET', `/api/acquisitions/${acqId}`);
          assert.equal(cur.status, 200);
          if (['completed', 'failed', 'cancelled'].includes(cur.json?.state)) {
            finalAcq = cur.json;
            break;
          }
          await sleep(150);
        }

        assert.ok(finalAcq, '4-seg TCP-reset acquisition timed out');
        assert.equal(
          finalAcq.state,
          'completed',
          `Expected completed after 4-seg mid-chunk TCP reset recovery, got: ${JSON.stringify(finalAcq)}`,
        );
        const recoveryMs = Number((performance.now() - t0).toFixed(1));

        assert.equal(upstream.state.tcpResetsInjected, 2);
        const severedHits4 = upstream.state.tcpResetRangeHits.filter((h) => h.severed);
        const cleanHits4 = upstream.state.tcpResetRangeHits.filter(
          (h) => !h.severed && h.length > 1,
        );
        const exactResumed4 = cleanHits4.filter((c) =>
          severedHits4.some((s) => c.start === s.start + s.deliveredBeforeReset),
        );
        if (exactResumed4.length === 0) {
          diagnostics.push({
            id: 'BUG-ENGINE-RESTORE-UNSORTED-SEGMENTS',
            severity: 'medium',
            summary:
              'When segments_per_file >= 3, SegmentTable::split_largest (segment/mod.rs:138) appends split sub-segments to the end of Vec<Segment> out of start-offset order, while SegmentTable::restore (segment/mod.rs:80) validates start == cursor without sorting records by start first, causing >=3-segment .segrecord files to be rejected as stale and re-downloaded from byte 0 on retry/restart.',
            observed_4seg_hits: upstream.state.tcpResetRangeHits,
          });
          console.warn(
            '  [diagnostic] BUG_CONFIRMED(>=3-segment .segrecord unsorted split_largest rejected by SegmentTable::restore -> restarted from byte 0)',
          );
        }

        // Verify 100% byte-exact SHA-256 on disk for 4-segment download as well
        const diskMatches = findFilesRecursive(downloadsDir).filter((p) =>
          p.endsWith('Chaos.TcpReset.2026.2160p.HEVC.mkv'),
        );
        assert.equal(diskMatches.length, 1, `Expected 1 finalized MKV, got ${JSON.stringify(diskMatches)}`);
        const diskBytes = readFileSync(diskMatches[0]);
        assert.equal(diskBytes.length, THREE_HALF_MIB);
        const actualSha = sha256Hex(diskBytes);
        assert.equal(actualSha, expectedTcpResetSha256, 'Post-TCP-reset SHA-256 mismatch!');

        return `${sev2.length + severedHits4.length} mid-chunk TCP resets survived, ${exactResumed2.length} exact-offset 206 resumes (start+128KiB) + work-stealing verified, 2x 3.5 MiB SHA-256=${actualSha.slice(0, 16)}… (${recoveryMs} ms)`;
      },
    );

    // ========================================================================
    // Scenario 2: Abrupt SIGKILL (`kill -9`) Mid-Flight Crash & SQLite WAL Restart Recovery
    // ========================================================================
    await runScenario(
      2,
      'Abrupt SIGKILL (kill -9) Mid-Flight Crash & SQLite WAL + AES-256-GCM Restart Recovery',
      async () => {
        // 1) Seed persisted library movie + series on disk & adopt into SQLite WAL
        const bladeRunnerDir = path.join(moviesDir, 'Blade Runner 2049 (2017)');
        mkdirSync(bladeRunnerDir, { recursive: true });
        writeFileSync(path.join(bladeRunnerDir, 'Blade Runner 2049 (2017).mkv'), valid2160pMkv);

        const severanceDir = path.join(tvDir, 'Severance (2022)', 'Season 01');
        mkdirSync(severanceDir, { recursive: true });
        writeFileSync(
          path.join(severanceDir, 'Severance.2022.S01E01.2160p.WEB-DL.HEVC.mkv'),
          valid2160pMkv,
        );

        const scanBefore = await api.authed('POST', '/api/library/scan', {
          body: { kind: 'all' },
        });
        assert.equal(scanBefore.status, 200, `Pre-SIGKILL library scan: ${scanBefore.rawText}`);
        assert.equal(scanBefore.json?.movies_adopted, 1);
        assert.equal(scanBefore.json?.series_adopted, 1);

        // 2) Persist AES-256-GCM encrypted `subdl` and `torznab` plugin credentials
        const subdlCreate = await api.authed('POST', '/api/plugin-instances', {
          body: {
            plugin: 'subdl',
            name: 'Chaos WAL Encrypted Subdl',
            enabled: true,
            settings: { url: upstream.baseUrl, download_url: upstream.baseUrl },
            secrets: { api_key: SUBDL_SECRET_CANARY },
          },
        });
        assert.equal(subdlCreate.status, 201, `Create subdl: ${subdlCreate.rawText}`);
        subdlPluginId = subdlCreate.json.id;

        const tzCreate = await api.authed('POST', '/api/plugin-instances', {
          body: {
            plugin: 'torznab',
            name: 'Chaos WAL Encrypted Torznab',
            enabled: false, // disabled during general fanout until tested directly
            settings: {
              url: `${upstream.baseUrl}/torznab-healthy/api`,
              format: 'torznab',
              min_gap_ms: 0,
            },
            secrets: { api_key: TORZNAB_SECRET_CANARY },
          },
        });
        assert.equal(tzCreate.status, 201, `Create torznab: ${tzCreate.rawText}`);
        persistedTorznabPluginId = tzCreate.json.id;

        // Verify raw SQLite DB & WAL bytes have 0 plaintext leaks
        scanDirForPlaintextSecrets(dataDir, [
          { label: 'Subdl secret canary', value: SUBDL_SECRET_CANARY },
          { label: 'Torznab secret canary', value: TORZNAB_SECRET_CANARY },
          { label: 'Admin password', value: ADMIN_PASS },
          { label: 'Admin API key', value: adminApiKey },
        ]);

        // 3) Launch throttled 3.5 MiB download and wait until actively `downloading`
        //    with partial `.segrecord` checkpoint + fresh uncheckpointed SQLite WAL writes!
        const sigkillAcqRes = await api.authed('POST', '/api/acquisitions', {
          body: { url: `${upstream.baseUrl}/chaos/sigkill-midflight-3.5mib.mkv` },
        });
        assert.equal(sigkillAcqRes.status, 201, `Start throttled acq: ${sigkillAcqRes.rawText}`);
        const sigkillAcqId = sigkillAcqRes.json.id;

        let activeMidFlight = false;
        const waitDlStart = performance.now();
        while (performance.now() - waitDlStart < 12_000) {
          const cur = await api.authed('GET', `/api/acquisitions/${sigkillAcqId}`);
          const segrecords = findFilesRecursive(downloadsDir).filter((p) =>
            p.endsWith('.segrecord'),
          );
          if (
            cur.status === 200 &&
            cur.json?.state === 'downloading' &&
            segrecords.length >= 1 &&
            upstream.state.sigkillBytesStreamedPreCrash >= 256 * 1024 &&
            upstream.state.sigkillBytesStreamedPreCrash < THREE_HALF_MIB - 512 * 1024
          ) {
            activeMidFlight = true;
            break;
          }
          await sleep(80);
        }
        assert.ok(
          activeMidFlight,
          `Download did not enter mid-flight checkpointed state (streamed=${upstream.state.sigkillBytesStreamedPreCrash})`,
        );

        // Write a tag right before SIGKILL so fresh WAL frames are sitting uncheckpointed in `-wal`
        const walTagRes = await api.authed('POST', '/api/arr/config/tags?library=radarr', {
          body: { label: 'pre-sigkill-wal-canary' },
        });
        assert.equal(walTagRes.status, 200);
        const bytesBeforeKill = upstream.state.sigkillBytesStreamedPreCrash;
        const oldPid = mainServer.child.pid;

        // 4) Hard `SIGKILL` (`kill -9`) with zero graceful shutdown!
        const killAt = performance.now();
        process.kill(oldPid, 'SIGKILL');
        const exitInfo = await mainServer.procState.exitPromise;
        assert.equal(exitInfo.signal, 'SIGKILL', `Expected SIGKILL exit, got ${JSON.stringify(exitInfo)}`);

        // Switch upstream to unthrottled Range serving for the post-crash recovery boot
        upstream.state.sigkillPostCrashFastMode = true;

        // 5) Immediately cold-boot a fresh `flasharr` on the EXACT SAME `FLASHARR_APPDATA_DIR`
        const port2 = await findFreePort();
        mainServer = await spawnFlasharr({
          binPath,
          port: port2,
          dataDir,
          staticDir,
          authMode: 'builtin',
          trackedChildren,
        });
        const walRestartMs = mainServer.bootMs;
        assert.equal(mainServer.healthJson?.status, 'ok');
        assert.equal(mainServer.healthJson?.version, '3.0.0');

        api = createApiClient(mainServer.baseUrl);
        api.setCookie(primarySessionCookie);

        // Verify persisted session cookie & X-Api-Key both work immediately after WAL recovery
        const meCookie = await api.authed('GET', '/api/auth/me');
        assert.equal(meCookie.status, 200, `Session lost after SIGKILL: ${meCookie.rawText}`);
        const meApiKey = await api.request('GET', '/api/auth/me', {
          headers: { 'X-Api-Key': adminApiKey },
        });
        assert.equal(meApiKey.status, 200, `API key lost after SIGKILL: ${meApiKey.rawText}`);

        // Verify persisted movies, series, and last-millisecond WAL tag survived intact
        const moviesAfter = await api.authed('GET', '/api/library/movies');
        assert.equal(moviesAfter.status, 200);
        assert.ok(
          moviesAfter.json?.items?.some((m) => m.title.includes('Blade Runner 2049') && m.has_file),
          'Adopted movie must survive SIGKILL WAL recovery',
        );
        const seriesAfter = await api.authed('GET', '/api/library/series');
        assert.equal(seriesAfter.status, 200);
        assert.ok(
          seriesAfter.json?.items?.some((s) => s.title.includes('Severance')),
          'Adopted series must survive SIGKILL WAL recovery',
        );
        const tagsAfter = await api.authed('GET', '/api/arr/config/tags?library=radarr');
        assert.equal(tagsAfter.status, 200);
        assert.ok(
          tagsAfter.json?.some((t) => t.label === 'pre-sigkill-wal-canary'),
          'Last-millisecond WAL tag write before SIGKILL must survive WAL recovery',
        );

        // Verify AES-256-GCM encrypted plugin credentials survived AND decrypt cleanly via live `/test` probes!
        const pluginsAfter = await api.authed('GET', '/api/plugin-instances');
        assert.equal(pluginsAfter.status, 200);
        assert.equal(pluginsAfter.rawText.includes(SUBDL_SECRET_CANARY), false);
        assert.equal(pluginsAfter.rawText.includes(TORZNAB_SECRET_CANARY), false);

        const subdlTest = await api.authed('POST', `/api/plugin-instances/${subdlPluginId}/test`);
        assert.equal(subdlTest.status, 200);
        assert.equal(
          subdlTest.json?.healthy,
          true,
          `Encrypted Subdl secret failed decryption after SIGKILL: ${subdlTest.rawText}`,
        );
        const tzTest = await api.authed(
          'POST',
          `/api/plugin-instances/${persistedTorznabPluginId}/test`,
        );
        assert.equal(tzTest.status, 200);
        assert.equal(
          tzTest.json?.healthy,
          true,
          `Encrypted Torznab secret failed decryption after SIGKILL: ${tzTest.rawText}`,
        );

        // 6) Verify interrupted acquisition recovers to `completed` with 100% exact SHA-256!
        let recoveredAcq = null;
        let nudgedViaApi = false;
        const recDeadline = performance.now() + 20_000;
        while (performance.now() < recDeadline) {
          const cur = await api.authed('GET', `/api/acquisitions/${sigkillAcqId}`);
          assert.equal(cur.status, 200);
          if (cur.json?.state === 'completed') {
            recoveredAcq = cur.json;
            break;
          }
          if (!nudgedViaApi && cur.json?.state === 'paused') {
            nudgedViaApi = true;
            await api.authed('POST', `/api/acquisitions/${sigkillAcqId}/resume`);
          } else if (!nudgedViaApi && cur.json?.state === 'failed') {
            nudgedViaApi = true;
            await api.authed('POST', `/api/acquisitions/${sigkillAcqId}/retry`);
          }
          await sleep(120);
        }
        assert.ok(recoveredAcq, 'Interrupted acquisition did not recover to completed after SIGKILL');
        const totalCrashRecoveryMs = Number((performance.now() - killAt).toFixed(1));

        const recoveredFiles = findFilesRecursive(downloadsDir).filter((p) =>
          p.endsWith('Chaos.Sigkill.Recovery.2026.2160p.HEVC.mkv'),
        );
        assert.equal(recoveredFiles.length, 1);
        const recoveredBytes = readFileSync(recoveredFiles[0]);
        assert.equal(recoveredBytes.length, THREE_HALF_MIB);
        const recoveredSha = sha256Hex(recoveredBytes);
        assert.equal(
          recoveredSha,
          expectedSigkillSha256,
          'Post-SIGKILL recovered file SHA-256 mismatch!',
        );

        // 7) Bonus Diagnostic Probe: Isolated ephemeral test of sub-1s SIGKILL BEFORE first `.segrecord` flush!
        const diagRoot = path.join(tempRoot, 'diag-sub1s');
        const diagData = path.join(diagRoot, 'data');
        const diagDl = path.join(diagRoot, 'dl');
        mkdirSync(diagData, { recursive: true });
        mkdirSync(diagDl, { recursive: true });
        let diagNote = 'sub-1s pre-flush window ok';
        let diagInst1 = null;
        let diagInst2 = null;
        try {
          const dPort1 = await findFreePort();
          diagInst1 = await spawnFlasharr({
            binPath,
            port: dPort1,
            dataDir: diagData,
            staticDir,
            trackedChildren,
          });
          const dApi1 = createApiClient(diagInst1.baseUrl);
          await dApi1.request('POST', '/api/setup', {
            body: { username: ADMIN_USER, password: ADMIN_PASS },
            captureCookie: true,
          });
          await dApi1.authed('PUT', '/api/settings/downloads', {
            body: {
              download_root: diagDl,
              max_concurrent: 2,
              speed_limit_kib: null,
              segments_per_file: 4,
              max_reassign_kib: 256,
              auto_speed_up: false,
            },
          });
          await dApi1.authed('POST', '/api/plugin-instances', {
            body: {
              plugin: 'http_host',
              name: 'Diag Host',
              enabled: true,
              settings: { allowed_hosts: '127.0.0.1' },
              secrets: {},
            },
          });
          const dAcq = await dApi1.authed('POST', '/api/acquisitions', {
            body: { url: `${upstream.baseUrl}/chaos/diag-sub1s-sigkill.mkv` },
          });
          // Wait ONLY until pre-allocated `.part` appears (well under 1.0s, BEFORE `.segrecord` exists!)
          const dWait = performance.now();
          let sawPartWithoutSegrecord = false;
          while (performance.now() - dWait < 900) {
            const files = findFilesRecursive(diagDl);
            const hasPart = files.some((f) => f.endsWith('.part') && statSync(f).size === THREE_HALF_MIB);
            const hasSeg = files.some((f) => f.endsWith('.segrecord'));
            if (hasPart && !hasSeg && upstream.state.diagFastPreAllocBytesSent > 0) {
              sawPartWithoutSegrecord = true;
              break;
            }
            await sleep(15);
          }
          if (sawPartWithoutSegrecord) {
            process.kill(diagInst1.child.pid, 'SIGKILL');
            await diagInst1.procState.exitPromise;
            upstream.state.diagPostCrashMode = true;
            const dPort2 = await findFreePort();
            diagInst2 = await spawnFlasharr({
              binPath,
              port: dPort2,
              dataDir: diagData,
              staticDir,
              trackedChildren,
            });
            const dApi2 = createApiClient(diagInst2.baseUrl);
            dApi2.setCookie(dApi1.getCookie());
            for (let i = 0; i < 40; i += 1) {
              const cur = await dApi2.authed('GET', `/api/acquisitions/${dAcq.json.id}`);
              if (cur.json?.state === 'completed') break;
              await sleep(100);
            }
            const dFinal = findFilesRecursive(diagDl).find((f) => f.endsWith('Diag.Sub1s.Sigkill.mkv'));
            if (dFinal) {
              const dSha = sha256Hex(readFileSync(dFinal));
              if (dSha !== expectedSigkillSha256) {
                diagNote = 'BUG_CONFIRMED(sub-1s pre-segrecord SIGKILL finalized zero-filled .part)';
                diagnostics.push({
                  id: 'BUG-ENGINE-SEGRECORD-PREALLOC-RACE',
                  severity: 'high',
                  summary:
                    'SIGKILL within <1.0s of segmented download start (after .part set_len(total) pre-allocation at workers.rs:118 but before first 1s flush_due .segrecord write at workers.rs:291) leaves full-size .part with no .segrecord; on restart transfer.rs:101 treats existing == provider_size as complete legacy download and finalizes zero-padded file with corrupt SHA-256.',
                  expected_sha256: expectedSigkillSha256,
                  actual_sha256: dSha,
                });
                console.warn(`  [diagnostic] ${diagNote}: actual=${dSha.slice(0, 16)}… != expected=${expectedSigkillSha256.slice(0, 16)}…`);
              }
            }
          }
        } finally {
          await stopFlasharr(diagInst1);
          await stopFlasharr(diagInst2);
          rmSync(diagRoot, { recursive: true, force: true });
        }

        return `wal_boot=${walRestartMs} ms, auto_resumed=${!nudgedViaApi} from ${(bytesBeforeKill / 1024).toFixed(0)} KiB streamed -> SHA-256=${recoveredSha.slice(0, 16)}… in ${totalCrashRecoveryMs} ms (movies/series/WAL-tag + AES-256-GCM secrets verified; ${diagNote})`;
      },
    );

    // ========================================================================
    // Scenario 3: Adversarial Archive & Malicious/Truncated Media Torture
    // ========================================================================
    await runScenario(
      3,
      'Adversarial Archives (Zip-Slip, Corrupt ZIP/RAR5, Encrypted RAR5) & ELF/Truncated Media Torture',
      async () => {
        // 1) Crafted PKZIP with Zip-Slip path-traversal entries (`../../../escaped-pwn.mkv`)
        const zipSlipDir = path.join(chaosScanRoot, 'ZipSlip Attack (2024)');
        mkdirSync(zipSlipDir, { recursive: true });
        writeFileSync(
          path.join(zipSlipDir, 'ZipSlip.Attack.2024.zip'),
          buildZipArchive([
            { name: '../../../escaped-pwn.mkv', data: valid2160pMkv },
            { name: '../../../../escaped-root-pwn.mkv', data: valid2160pMkv },
            { name: '..\\..\\..\\escaped-win-pwn.mkv', data: valid2160pMkv },
            { name: 'malware_payload.bat', data: Buffer.from('@echo off\r\ndel /q *') },
          ]),
        );

        // 2) Truncated corrupt `.zip`
        const corruptZipDir = path.join(chaosScanRoot, 'Corrupt Zip (2024)');
        mkdirSync(corruptZipDir, { recursive: true });
        writeFileSync(
          path.join(corruptZipDir, 'Corrupt.Archive.2024.zip'),
          Buffer.from([0x50, 0x4b, 0x03, 0x04, 0x14, 0x00, 0x08, 0x00, 0x08, 0x00, 0xff, 0xfe]),
        );

        // 3) Corrupt `RAR5` (`Rar!\x1a\x07\x01\x00` + truncated header)
        const corruptRar5Dir = path.join(chaosScanRoot, 'Corrupt Rar5 (2024)');
        mkdirSync(corruptRar5Dir, { recursive: true });
        writeFileSync(
          path.join(corruptRar5Dir, 'Corrupt.Volume.2024.rar'),
          buildCorruptTruncatedRar5(),
        );

        // 4) Encrypted `RAR5` (both header-encrypted RAR5_HEAD_CRYPT & file-encrypted RAR5_EXTRA_FILE_CRYPT)
        const encHeaderRar5Dir = path.join(chaosScanRoot, 'Encrypted Header Rar5 (2024)');
        mkdirSync(encHeaderRar5Dir, { recursive: true });
        writeFileSync(
          path.join(encHeaderRar5Dir, 'EncryptedHeader.2024.rar'),
          buildEncryptedHeaderRar5(),
        );

        const encEntryRar5Dir = path.join(chaosScanRoot, 'Encrypted Entry Rar5 (2024)');
        mkdirSync(encEntryRar5Dir, { recursive: true });
        writeFileSync(
          path.join(encEntryRar5Dir, 'EncryptedEntry.2024.rar'),
          buildEncryptedEntryRar5(),
        );

        // 5) Truncated 10-byte `.mkv`
        const truncMkvDir = path.join(chaosScanRoot, 'Truncated Video (2024)');
        mkdirSync(truncMkvDir, { recursive: true });
        writeFileSync(
          path.join(truncMkvDir, 'Truncated.Video.2024.2160p.mkv'),
          Buffer.from([0x1a, 0x45, 0xdf, 0xa3, 0x9f, 0x42, 0x86, 0x81, 0x01, 0x42]),
        );

        // 6) Linux ELF binary (`\x7fELF...`) disguised as `.mkv`
        const elfMkvDir = path.join(chaosScanRoot, 'Disguised Elf (2024)');
        mkdirSync(elfMkvDir, { recursive: true });
        writeFileSync(
          path.join(elfMkvDir, 'Disguised.Elf.2024.2160p.mkv'),
          buildDisguisedElfBinary(4096),
        );

        // 7) Valid sibling synthetic `3840x2160 HEVC` `.mkv` inside the same scan root!
        const validSiblingDir = path.join(chaosScanRoot, 'Oppenheimer (2023)');
        mkdirSync(validSiblingDir, { recursive: true });
        writeFileSync(path.join(validSiblingDir, 'Oppenheimer (2023).mkv'), valid2160pMkv);

        // Trigger disk scan across the entire adversarial tree
        const scanRes = await api.authed('POST', '/api/library/scan', {
          body: { kind: 'movie', path: chaosScanRoot },
        });
        assert.equal(scanRes.status, 200, `Adversarial POST /api/library/scan: ${scanRes.rawText}`);
        assert.equal(
          scanRes.json?.movies_adopted,
          1,
          `Expected ONLY valid sibling movie Oppenheimer (2023) adopted, got: ${scanRes.rawText}`,
        );
        assert.equal(scanRes.json?.files_adopted, 1);

        // Also exercise post-download acquisition unpack of Zip-Slip + Disguised ELF + Valid MKV `.zip`
        const acqZipRes = await api.authed('POST', '/api/acquisitions', {
          body: {
            url: `${upstream.baseUrl}/chaos/adversarial-bundle.zip`,
            media: {
              type: 'movie',
              tmdb: 438631,
              title: 'Dune',
              year: 2021,
            },
            target: { kind: 'movie' },
          },
        });
        assert.equal(acqZipRes.status, 201, `Post-download zip acquisition: ${acqZipRes.rawText}`);
        let zipAcqState = null;
        for (let i = 0; i < 60; i += 1) {
          const cur = await api.authed('GET', `/api/acquisitions/${acqZipRes.json.id}`);
          if (['completed', 'failed'].includes(cur.json?.state)) {
            zipAcqState = cur.json.state;
            break;
          }
          await sleep(100);
        }
        assert.equal(zipAcqState, 'completed', 'Post-download zip unpack + valid MKV placement must complete');

        // Verify ZERO files escaped outside target directories anywhere in tempRoot or its ancestors!
        const allTempFiles = findFilesRecursive(tempRoot);
        const escapedNames = [
          'escaped-pwn.mkv',
          'escaped-root-pwn.mkv',
          'escaped-win-pwn.mkv',
          'escaped-acq-pwn.mkv',
          'escaped-acq-win.mkv',
          'malware_payload.bat',
          'trojan_dropper.exe',
          'FakeDisguisedElf.mkv',
        ];
        for (const badName of escapedNames) {
          assert.equal(
            allTempFiles.some((p) => path.basename(p) === badName),
            false,
            `SECURITY VIOLATION: Adversarial entry ${badName} was written to disk!`,
          );
          assert.equal(
            existsSync(path.resolve(chaosScanRoot, '..', badName)),
            false,
            `SECURITY VIOLATION: ${badName} escaped above chaosScanRoot!`,
          );
        }

        // Verify corrupt/encrypted RAR5 & corrupt ZIP left NO `.unpacked/.complete` marker
        for (const badArchiveDir of [
          corruptZipDir,
          corruptRar5Dir,
          encHeaderRar5Dir,
          encEntryRar5Dir,
        ]) {
          assert.equal(
            existsSync(path.join(badArchiveDir, '.unpacked', '.complete')),
            false,
            `Corrupt/encrypted archive folder ${badArchiveDir} must not have .unpacked/.complete`,
          );
        }

        // Verify disguised ELF `.mkv` and truncated 10-byte `.mkv` were explicitly rejected by MediaProbe
        const unmatched = scanRes.json?.unmatched_files ?? [];
        const elfRej = unmatched.find((u) => u.path.includes('Disguised.Elf.2024.2160p.mkv'));
        const truncRej = unmatched.find((u) => u.path.includes('Truncated.Video.2024.2160p.mkv'));
        assert.ok(elfRej && /probe_rejected|ELF/i.test(elfRej.reason), `Expected ELF probe_rejected, got ${JSON.stringify(elfRej)}`);
        assert.ok(truncRej && /probe_rejected/i.test(truncRej.reason), `Expected truncated MKV probe_rejected, got ${JSON.stringify(truncRej)}`);

        // Verify valid sibling `Oppenheimer (2023)` AND unpacked `Dune (2021)` are adopted, and `/api/health` is 200
        await api.authed('POST', '/api/library/sync');
        const moviesList = await api.authed('GET', '/api/library/movies');
        assert.equal(moviesList.status, 200);
        const titles = moviesList.json.items.map((m) => m.title);
        assert.ok(titles.includes('Oppenheimer'), `Expected Oppenheimer adopted, got ${JSON.stringify(titles)}`);
        assert.ok(
          !titles.some((t) => /Elf|Truncated|ZipSlip|Corrupt|Encrypted/i.test(t)),
          `Malicious/corrupt title leaked into library: ${JSON.stringify(titles)}`,
        );

        const healthCheck = await api.request('GET', '/api/health');
        assert.equal(healthCheck.status, 200);

        return '0 Zip-Slip escapes, corrupt ZIP/RAR5 + encrypted RAR5 + ELF/truncated MKV rejected cleanly, valid 2160p HEVC MKV adopted';
      },
    );

    // ========================================================================
    // Scenario 4: Strict `trusted_proxy` M10 Auth Anti-Spoof & Session Torture
    // ========================================================================
    await runScenario(
      4,
      'Strict trusted_proxy M10 Anti-Spoof, Header Smuggling & Session Tampering Torture',
      async () => {
        // Clone dataDir (with real persisted admin user, session, and API key!) into two ephemeral data dirs
        // so we prove `trusted_proxy` rejects EVEN OTHERWISE-VALID API keys & session cookies!
        const untrustedProxyData = path.join(tempRoot, 'data-proxy-untrusted');
        const trustedProxyData = path.join(tempRoot, 'data-proxy-trusted');
        mkdirSync(untrustedProxyData, { recursive: true });
        mkdirSync(trustedProxyData, { recursive: true });
        for (const fname of readdirSync(dataDir)) {
          cpSync(path.join(dataDir, fname), path.join(untrustedProxyData, fname), { recursive: true });
          cpSync(path.join(dataDir, fname), path.join(trustedProxyData, fname), { recursive: true });
        }

        // ---- 4A: `trusted_proxy` with `FLASHARR_TRUSTED_PROXIES=10.255.255.1/32` (127.0.0.1 UNTRUSTED)
        let proxyUntrustedSrv = null;
        let proxyTrustedSrv = null;
        try {
          const portUntrusted = await findFreePort();
          proxyUntrustedSrv = await spawnFlasharr({
            binPath,
            port: portUntrusted,
            dataDir: untrustedProxyData,
            staticDir,
            authMode: 'trusted_proxy',
            trustedProxies: '10.255.255.1/32',
            trackedChildren,
          });
          const untrustedClient = createApiClient(proxyUntrustedSrv.baseUrl);

          // Forged `Remote-User: admin` + forged `X-Forwarded-For: 10.255.255.1` + `X-Real-IP` -> 401!
          const spoofXff = await untrustedClient.request('GET', '/api/auth/me', {
            headers: {
              'Remote-User': 'admin',
              'X-Forwarded-For': '10.255.255.1',
              'X-Real-IP': '10.255.255.1',
              Forwarded: 'for=10.255.255.1;proto=https',
            },
          });
          assert.equal(spoofXff.status, 401, `Forged XFF must fail closed 401: ${spoofXff.rawText}`);
          assert.equal(spoofXff.json?.error?.code, 'session_required');

          // Real valid `X-Api-Key` and real valid `flasharr_session` cookie rejected in `trusted_proxy` mode!
          const keyInProxyOnly = await untrustedClient.request('GET', '/api/auth/me', {
            headers: { 'X-Api-Key': adminApiKey },
          });
          assert.equal(keyInProxyOnly.status, 401, 'trusted_proxy mode must reject local X-Api-Key');

          const cookieInProxyOnly = await untrustedClient.request('GET', '/api/auth/me', {
            headers: { Cookie: primarySessionCookie },
          });
          assert.equal(
            cookieInProxyOnly.status,
            401,
            'trusted_proxy mode must reject local flasharr_session cookie',
          );

          await stopFlasharr(proxyUntrustedSrv);
          proxyUntrustedSrv = null;

          // ---- 4B: `trusted_proxy` with `FLASHARR_TRUSTED_PROXIES=127.0.0.1/32` (Header Smuggling Torture)
          const portTrusted = await findFreePort();
          proxyTrustedSrv = await spawnFlasharr({
            binPath,
            port: portTrusted,
            dataDir: trustedProxyData,
            staticDir,
            authMode: 'trusted_proxy',
            trustedProxies: '127.0.0.1/32',
            trackedChildren,
          });

          // Empty / whitespace-only `Remote-User:    ` -> 401
          const emptyHdr = await rawHttpRequest({
            port: portTrusted,
            path: '/api/auth/me',
            rawHeaders: ['Remote-User', '   '],
          });
          assert.equal(emptyHdr.status, 401, `Whitespace Remote-User must be 401: ${emptyHdr.rawText}`);

          // Internal whitespace `Remote-User: admin evil` -> 401
          const spaceHdr = await rawHttpRequest({
            port: portTrusted,
            path: '/api/auth/me',
            rawHeaders: ['Remote-User', 'admin evil'],
          });
          assert.equal(spaceHdr.status, 401, `Internal-space Remote-User must be 401: ${spaceHdr.rawText}`);

          // Overlong (>128 chars) `Remote-User` -> 401
          const overlongHdr = await rawHttpRequest({
            port: portTrusted,
            path: '/api/auth/me',
            rawHeaders: ['Remote-User', 'a'.repeat(135)],
          });
          assert.equal(overlongHdr.status, 401, 'Overlong Remote-User (>128 B) must be 401');

          // True wire-level duplicate `Remote-User` headers -> 401
          const dupHdr = await rawHttpRequest({
            port: portTrusted,
            path: '/api/auth/me',
            rawHeaders: ['Remote-User', 'authelia_operator', 'Remote-User', 'admin'],
          });
          assert.equal(dupHdr.status, 401, `Duplicate Remote-User headers must be 401: ${dupHdr.rawText}`);

          // Clean `Remote-User: authelia_operator` -> 200 OK!
          const cleanHdr = await rawHttpRequest({
            port: portTrusted,
            path: '/api/auth/me',
            rawHeaders: ['Remote-User', 'authelia_operator'],
          });
          assert.equal(cleanHdr.status, 200, `Valid Remote-User failed: ${cleanHdr.rawText}`);
          assert.equal(cleanHdr.json?.user?.username, 'authelia_operator');

          const cfgHdr = await rawHttpRequest({
            port: portTrusted,
            path: '/api/auth/config',
            rawHeaders: ['Remote-User', 'authelia_operator'],
          });
          assert.equal(cfgHdr.status, 200);
          assert.equal(cfgHdr.json?.authenticated_via_proxy, true);
          assert.equal(cfgHdr.json?.auth_mode, 'trusted_proxy');
        } finally {
          await stopFlasharr(proxyUntrustedSrv);
          await stopFlasharr(proxyTrustedSrv);
        }

        // ---- 4C: Main `builtin` server session tampering, wrong password & post-logout invalidation
        const rawToken = primarySessionCookie.replace(/^flasharr_session=/, '');
        const flippedChar = rawToken[0] === 'a' ? 'b' : 'a';
        const tamperedCookies = [
          `flasharr_session=${flippedChar}${rawToken.slice(1)}`,
          `flasharr_session=${rawToken.slice(0, 12)}`,
          'flasharr_session=',
          "flasharr_session=' OR 1=1;--",
        ];
        for (const badCookie of tamperedCookies) {
          const res = await api.request('GET', '/api/auth/me', {
            headers: { Cookie: badCookie },
          });
          assert.equal(res.status, 401, `Tampered cookie ${badCookie} must return 401`);
        }

        // Duplicate `X-Api-Key` header smuggling on builtin server -> 401
        const dupApiKey = await rawHttpRequest({
          port: mainServer.port,
          path: '/api/auth/me',
          rawHeaders: ['X-Api-Key', adminApiKey, 'X-Api-Key', 'smuggled-second-key'],
        });
        assert.equal(dupApiKey.status, 401, 'Duplicate X-Api-Key headers must be rejected 401');

        // Wrong-password login -> 401
        const badLogin = await api.request('POST', '/api/auth/login', {
          body: { username: ADMIN_USER, password: 'wrong-password-attempt-999' },
        });
        assert.equal(badLogin.status, 401);
        assert.notEqual(badLogin.json?.error?.code, 'session_required');

        // Fresh login -> verify 200 -> logout -> verify immediate 401 on invalidated session token
        const tempClient = createApiClient(mainServer.baseUrl);
        const goodLogin = await tempClient.request('POST', '/api/auth/login', {
          body: { username: ADMIN_USER, password: ADMIN_PASS },
          captureCookie: true,
        });
        assert.equal(goodLogin.status, 200);
        const tempCookie = tempClient.getCookie();
        assert.ok(tempCookie && tempCookie !== primarySessionCookie);

        const beforeLogout = await tempClient.authed('GET', '/api/auth/me');
        assert.equal(beforeLogout.status, 200);

        const logoutRes = await tempClient.authed('POST', '/api/auth/logout');
        assert.equal(logoutRes.status, 204);

        const afterLogout = await api.request('GET', '/api/auth/me', {
          headers: { Cookie: tempCookie },
        });
        assert.equal(afterLogout.status, 401, 'Logged-out flasharr_session must immediately return 401');

        return 'untrusted XFF spoof(401), local key/cookie in trusted_proxy(401), whitespace/dup Remote-User(401), clean SSO(200), tampered/logged-out session(401)';
      },
    );

    // ========================================================================
    // Scenario 5: API Fuzzing, SQLi, Path Traversal & Oversized Payload (Zero 500s)
    // ========================================================================
    await runScenario(
      5,
      'API Fuzzing, SQLi Strings, Path Traversal & 3.2 MiB Oversized Payload Resilience (Zero 500s)',
      async () => {
        const moviesBeforeFuzz = await api.authed('GET', '/api/library/movies');
        const initialMovieCount = moviesBeforeFuzz.json?.total ?? 0;

        const oversizedJson = JSON.stringify({
          url: `http://127.0.0.1/${'A'.repeat(3_200_000)}.mkv`,
        });

        const fuzzMatrix = [
          // POST /api/acquisitions
          { label: 'acq:truncated-json', method: 'POST', path: '/api/acquisitions', rawBody: '{bad' },
          { label: 'acq:wrong-type-url', method: 'POST', path: '/api/acquisitions', body: { url: 12345 } },
          {
            label: 'acq:missing-content-type',
            method: 'POST',
            path: '/api/acquisitions',
            rawBody: '{"url":"http://127.0.0.1/x.mkv"}',
            omitContentType: true,
          },
          {
            label: 'acq:null-byte-host',
            method: 'POST',
            path: '/api/acquisitions',
            body: { url: 'http://127.0\u0000.0.1/evil-null.mkv' },
          },
          {
            label: 'acq:null-byte-ftp-scheme',
            method: 'POST',
            path: '/api/acquisitions',
            body: { url: 'ftp://127.0.0.1/evil\u0000file.mkv' },
          },
          {
            label: 'acq:sqli-scheme',
            method: 'POST',
            path: '/api/acquisitions',
            body: { url: "sql://' OR 1=1; DROP TABLE movies;--" },
          },
          {
            label: 'acq:blank-media-title',
            method: 'POST',
            path: '/api/acquisitions',
            body: {
              url: `${upstream.baseUrl}/chaos/perm-recovery.mkv`,
              media: { type: 'movie', tmdb: 1, title: '   ' },
            },
          },
          {
            label: 'acq:oversized-3.2mib',
            method: 'POST',
            path: '/api/acquisitions',
            rawBody: oversizedJson,
          },

          // POST /api/searches
          { label: 'search:truncated-json', method: 'POST', path: '/api/searches', rawBody: '{"media":' },
          { label: 'search:wrong-types', method: 'POST', path: '/api/searches', body: { media: 99999 } },
          {
            label: 'search:negative-tmdb',
            method: 'POST',
            path: '/api/searches',
            body: {
              media: { type: 'movie', tmdb: -42, title: 'Neg' },
              target: { kind: 'movie' },
            },
          },
          {
            label: 'search:null-byte-sqli-empty',
            method: 'POST',
            path: '/api/searches',
            body: {
              media: { type: 'unknown_kind', title: "' OR 1=1; DROP TABLE movies;--\u0000" },
              target: { kind: 'movie' },
            },
          },

          // POST /api/arr/radarr/movies + /api/library/movies + /api/arr/config/root-folders
          {
            label: 'arr-radarr-legacy:sqli',
            method: 'POST',
            path: '/api/arr/radarr/movies',
            body: { title: "' OR 1=1; DROP TABLE movies;--", tmdb_id: -1, path: '../../../etc' },
          },
          {
            label: 'lib-movies:negative-ids',
            method: 'POST',
            path: '/api/library/movies',
            body: {
              tmdb_id: -500,
              root_folder_id: -99,
              quality_profile_id: -1,
              monitored: true,
            },
          },
          {
            label: 'lib-movies:wrong-types',
            method: 'POST',
            path: '/api/library/movies',
            body: { tmdb_id: "1' OR '1'='1" },
          },
          {
            label: 'lib-movies:delete-negative-id',
            method: 'DELETE',
            path: '/api/library/movies/-999999',
          },
          {
            label: 'root-folder:empty-path',
            method: 'POST',
            path: '/api/arr/config/root-folders?library=radarr',
            body: { path: '   ' },
          },
          {
            label: 'root-folder:invalid-library-sqli',
            method: 'POST',
            path: "/api/arr/config/root-folders?library=radarr' OR '1'='1",
            body: { path: moviesDir },
          },

          // POST /api/plugin-instances
          {
            label: 'plugin:sqli-unknown-type',
            method: 'POST',
            path: '/api/plugin-instances',
            body: {
              plugin: "torznab'; DROP TABLE plugin_instances;--",
              name: 'Evil',
              enabled: true,
              settings: {},
              secrets: {},
            },
          },
          {
            label: 'plugin:wrong-json-types',
            method: 'POST',
            path: '/api/plugin-instances',
            body: { plugin: 123, name: ['bad'], settings: 'not-a-map' },
          },
          {
            label: 'plugin:torznab-control-secret-and-ftp',
            method: 'POST',
            path: '/api/plugin-instances',
            body: {
              plugin: 'torznab',
              name: 'Bad Torznab',
              enabled: true,
              settings: { url: 'ftp://user:pass@127.0.0.1/api' },
              secrets: { api_key: 'bad\u0000control' },
            },
          },

          // POST /api/library/migrate + /api/library/migrate/arr + /api/library/scan
          {
            label: 'migrate-root:not-found',
            method: 'POST',
            path: '/api/library/migrate',
            body: { kind: 'radarr', url: 'http://127.0.0.1:1', api_key: 'x' },
          },
          {
            label: 'migrate-arr:file-scheme-traversal',
            method: 'POST',
            path: '/api/library/migrate/arr',
            body: {
              kind: 'radarr',
              url: 'file:///etc/passwd',
              api_key: "' OR 1=1;--\u0000",
              path_mappings: [{ from: '../../../', to: '/etc' }],
            },
          },
          {
            label: 'scan:invalid-kind-sqli',
            method: 'POST',
            path: '/api/library/scan',
            body: { kind: "movie'; DROP TABLE movies;--", path: '../../../etc/shadow' },
          },

          // PUT /api/settings + /api/settings/:section
          {
            label: 'settings-root:not-found',
            method: 'PUT',
            path: '/api/settings',
            body: { download_root: '/tmp' },
          },
          {
            label: 'settings-unknown-section:sqli',
            method: 'PUT',
            path: '/api/settings/nonexistent_sqli_section',
            body: { evil: "' OR 1=1;--" },
          },
          {
            label: 'settings-downloads:dotdot-traversal',
            method: 'PUT',
            path: '/api/settings/downloads',
            body: {
              download_root: `${downloadsDir}/../../../etc`,
              max_concurrent: 3,
              speed_limit_kib: null,
              segments_per_file: 4,
              max_reassign_kib: 512,
              auto_speed_up: false,
            },
          },
          {
            label: 'settings-library:dotdot-traversal',
            method: 'PUT',
            path: '/api/settings/library',
            body: {
              movies_root: `${moviesDir}/../../../etc`,
              series_root: tvDir,
              link_kind: 'hardlink',
              symlink_real_base: null,
            },
          },
          {
            label: 'settings-downloads:negative-and-unknown-field',
            method: 'PUT',
            path: '/api/settings/downloads',
            body: {
              download_root: downloadsDir,
              segments_per_file: -20,
              unknown_injected_field: true,
            },
          },
        ];

        const statusHistogram = {};
        for (const item of fuzzMatrix) {
          const res = await api.authed(item.method, item.path, {
            body: item.body,
            rawBody: item.rawBody,
            omitContentType: item.omitContentType ?? false,
          });
          statusHistogram[res.status] = (statusHistogram[res.status] ?? 0) + 1;
          assert.ok(
            res.status >= 400 && res.status < 500,
            `Fuzz case [${item.label}] (${item.method} ${item.path}) returned ${res.status} (expected 4xx, ZERO 500s): ${res.rawText.slice(0, 240)}`,
          );
          assert.notEqual(res.status, 500, `HTTP 500 on fuzz case ${item.label}!`);
        }

        // Diagnostic probe on POST /api/arr/config/root-folders for `..` traversal & NUL byte handling
        const rfTraversalPath = `${tempRoot}/rf-sub/../rf-traversal-probe`;
        const rfDotDot = await api.authed('POST', '/api/arr/config/root-folders?library=radarr', {
          body: { path: rfTraversalPath },
        });
        if (rfDotDot.status === 200 && rfDotDot.json?.id) {
          await api.authed('DELETE', `/api/arr/config/root-folders/${rfDotDot.json.id}?library=radarr`);
        }
        const rfNull = await api.authed('POST', '/api/arr/config/root-folders?library=radarr', {
          body: { path: `${moviesDir}/null\u0000probe` },
        });
        if (rfDotDot.status === 200 || rfNull.status === 500) {
          diagnostics.push({
            id: 'BUG-ARR-ROOT-FOLDER-VALIDATION-AND-NUL-500',
            severity: 'medium',
            summary:
              'POST /api/arr/config/root-folders (EmbeddedLibraryManager::add_root_folder_impl at admin_config.rs:50-66) lacks the absolute-path / ".." traversal / NUL-byte checks enforced by PUT /api/settings/library & downloads: ".." paths are accepted (200) and NUL bytes reach std::fs::create_dir_all -> io::ErrorKind::InvalidInput -> fs_sync.rs:24 CoreError::permanent -> HTTP 500 instead of 422.',
            dotdot_status: rfDotDot.status,
            nul_byte_status: rfNull.status,
          });
          console.warn(
            `  [diagnostic] BUG_CONFIRMED(POST /api/arr/config/root-folders dotdot=${rfDotDot.status}, nul_byte=${rfNull.status})`,
          );
        }

        // Also fire a valid search with SQLi string in `title` to prove SQLite FTS5 & SQL queries escape safely!
        const sqliSearch = await api.authed('POST', '/api/searches', {
          body: {
            media: {
              type: 'movie',
              title: "Inception' OR 1=1; DROP TABLE movies;--",
              year: 2010,
            },
            target: { kind: 'movie' },
          },
        });
        assert.notEqual(sqliSearch.status, 500, `SQLi title search returned 500: ${sqliSearch.rawText}`);
        if (sqliSearch.status === 201 && sqliSearch.json?.id) {
          await api.authed('DELETE', `/api/searches/${sqliSearch.json.id}`);
        }

        // Verify SQLite tables & server health remain 100% intact
        const moviesAfterFuzz = await api.authed('GET', '/api/library/movies');
        assert.equal(moviesAfterFuzz.status, 200);
        assert.equal(
          moviesAfterFuzz.json?.total,
          initialMovieCount,
          'SQLi fuzzing must not alter or drop movies table rows',
        );
        const health = await api.request('GET', '/api/health');
        assert.equal(health.status, 200);

        return `${fuzzMatrix.length + 1} adversarial requests -> 0 HTTP 500s (statuses=${JSON.stringify(statusHistogram)}), SQLite intact`;
      },
    );

    // ========================================================================
    // Scenario 6: Faulty Upstream Fanout Isolation (`503`, `429`, HTML & Hung)
    // ========================================================================
    await runScenario(
      6,
      'Faulty Upstream Fanout Isolation (503, 429, Malformed HTML & Hung Socket vs Healthy Torznab)',
      async () => {
        const createdIds = [];
        try {
          const specs = [
            { name: 'Chaos Torznab 503', path: '/torznab-503/api', key: 'k503' },
            { name: 'Chaos Torznab 429', path: '/torznab-429/api', key: 'k429' },
            { name: 'Chaos Torznab HTML', path: '/torznab-html-garbage/api', key: 'khtml' },
            { name: 'Chaos Torznab Hung', path: '/torznab-hung/api', key: 'khung' },
            { name: 'Chaos Torznab Healthy', path: '/torznab-healthy/api', key: HEALTHY_TORZNAB_KEY },
          ];

          let healthyId = '';
          for (const sp of specs) {
            const r = await api.authed('POST', '/api/plugin-instances', {
              body: {
                plugin: 'torznab',
                name: sp.name,
                enabled: true,
                settings: {
                  url: `${upstream.baseUrl}${sp.path}`,
                  format: 'torznab',
                  min_gap_ms: 0,
                },
                secrets: { api_key: sp.key },
              },
            });
            assert.equal(r.status, 201, `Create ${sp.name}: ${r.rawText}`);
            createdIds.push(r.json.id);
            if (sp.key === HEALTHY_TORZNAB_KEY) healthyId = r.json.id;
          }

          const ws = await openWsSession(mainServer.wsUrl, api.getCookie());
          try {
            const tSearchStart = performance.now();
            const startRes = await api.authed('POST', '/api/searches', {
              body: {
                media: {
                  type: 'movie',
                  tmdb: 438631,
                  imdb: 'tt1160419',
                  title: 'Dune',
                  year: 2021,
                },
                target: { kind: 'movie' },
              },
            });
            assert.equal(startRes.status, 201, `Start fanout search: ${startRes.rawText}`);
            const searchId = startRes.json.id;
            const topic = startRes.json.topic;

            ws.send({ type: 'subscribe', topic, after: 0 });
            await ws.waitForFrame(
              (f) => f.type === 'subscribed' && f.topic === topic,
              `subscribed:${topic}`,
            );

            // Progressive guarantee: Healthy indexer's candidates MUST arrive quickly (< 5s),
            // long before the 15s hung socket times out!
            await ws.waitForFrame(
              (f) =>
                f.type === 'events' &&
                f.topic === topic &&
                f.items.some(
                  (it) =>
                    it.event?.kind === 'search_candidates' && it.event?.source === healthyId,
                ),
              'healthy-candidates-progressive',
              6000,
            );
            const firstHealthyMs = Number((performance.now() - tSearchStart).toFixed(1));
            assert.ok(
              firstHealthyMs < 5000,
              `Healthy candidates took ${firstHealthyMs} ms (must not wait for 15s hung source!)`,
            );

            // Now wait for net_guard's 15s FETCH_TIMEOUT to cut off the hung socket and emit `search_done`!
            await ws.waitForFrame(
              (f) =>
                f.type === 'events' &&
                f.topic === topic &&
                f.items.some((it) => it.event?.kind === 'search_done'),
              'fanout-search_done',
              25_000,
            );
            const totalFanoutMs = Number((performance.now() - tSearchStart).toFixed(1));

            const allSearchEvents = ws.frames
              .filter((f) => f.type === 'events' && f.topic === topic)
              .flatMap((f) => f.items.map((it) => it.event));
            const failedSources = allSearchEvents.filter((e) => e.kind === 'search_source_failed');
            assert.ok(
              failedSources.length >= 4,
              `Expected >= 4 search_source_failed events (503, 429, HTML, hung), got ${failedSources.length}: ${JSON.stringify(failedSources)}`,
            );

            const snap = await api.authed('GET', `/api/searches/${searchId}`);
            assert.equal(snap.status, 200);
            assert.equal(snap.json?.state, 'finished');
            assert.ok(
              (snap.json?.rows?.length ?? 0) >= 2,
              `Expected >= 2 healthy ranked rows in finished snapshot, got ${snap.rawText}`,
            );
            assert.ok(
              upstream.state.torznab503Hits >= 1 &&
                upstream.state.torznab429Hits >= 1 &&
                upstream.state.torznabGarbageHtmlHits >= 1 &&
                upstream.state.torznabHungHits >= 1 &&
                upstream.state.torznabHealthyHits >= 1,
              `Expected all 5 mock indexers queried: ${JSON.stringify(upstream.state)}`,
            );

            return `healthy results progressive in ${firstHealthyMs} ms while hung socket stalled; 4 faulty sources isolated (${failedSources.length} failed events) -> finished in ${totalFanoutMs} ms`;
          } finally {
            ws.close();
          }
        } finally {
          for (const id of createdIds) {
            await api.authed('DELETE', `/api/plugin-instances/${id}`);
          }
        }
      },
    );

    // ========================================================================
    // Scenario 7: Filesystem Permission Fault Recovery (`0555` -> `0755`)
    // ========================================================================
    await runScenario(
      7,
      'Filesystem Permission Fault Recovery (Read-Only 0555 -> Clean Error -> Restore 0755 -> Resume)',
      async () => {
        const isRootUid = typeof process.getuid === 'function' && process.getuid() === 0;
        if (isRootUid) {
          return 'UID 0 detected (root bypasses POSIX 0555 DAC); skipped EACCES assertion cleanly';
        }

        // Seed a movie inside `roMoviesDir` and adopt it while writable (`0755`)
        const roFilmDir = path.join(roMoviesDir, 'Arrival (2016)');
        mkdirSync(roFilmDir, { recursive: true });
        chmodRestoreDirs.add(roFilmDir);
        const roFilmPath = path.join(roFilmDir, 'Arrival (2016).mkv');
        writeFileSync(roFilmPath, permPayload);

        const scanRo = await api.authed('POST', '/api/library/scan', {
          body: { kind: 'movie', path: roMoviesDir },
        });
        assert.equal(scanRo.status, 200);
        await api.authed('POST', '/api/library/sync');
        const moviesBefore = await api.authed('GET', '/api/library/movies');
        const arrivalMovie = moviesBefore.json.items.find((m) => m.title === 'Arrival');
        assert.ok(arrivalMovie, 'Expected adopted Arrival movie in roMoviesDir');

        try {
          // Point download_root at `roDownloadsDir` and lock BOTH directories down to `0555` (r-xr-xr-x)!
          const setRoDl = await api.authed('PUT', '/api/settings/downloads', {
            body: {
              download_root: roDownloadsDir,
              max_concurrent: 4,
              speed_limit_kib: null,
              segments_per_file: 2,
              max_reassign_kib: 256,
              auto_speed_up: false,
            },
          });
          assert.equal(setRoDl.status, 200);
          await sleep(80);

          chmodSync(roDownloadsDir, 0o555);
          chmodSync(roFilmDir, 0o555);

          // 1) Write fault: acquisition into `0555` read-only root must transition to `failed` cleanly (zero panic!)
          const failAcq = await api.authed('POST', '/api/acquisitions', {
            body: { url: `${upstream.baseUrl}/chaos/perm-recovery.mkv` },
          });
          assert.equal(failAcq.status, 201, `Create RO acquisition: ${failAcq.rawText}`);
          const permAcqId = failAcq.json.id;

          let failedCleanly = null;
          for (let i = 0; i < 40; i += 1) {
            const cur = await api.authed('GET', `/api/acquisitions/${permAcqId}`);
            assert.equal(cur.status, 200);
            if (cur.json?.state === 'failed') {
              failedCleanly = cur.json;
              break;
            }
            await sleep(80);
          }
          assert.ok(
            failedCleanly,
            'Download into 0555 read-only root must transition cleanly to failed without hanging',
          );

          // 2) Delete fault: deleting a movie whose parent directory is `0555` must NOT crash or panic!
          const delRoRes = await api.authed(
            'DELETE',
            `/api/library/movies/${arrivalMovie.library_id}?delete_files=true`,
          );
          assert.ok(
            delRoRes.status < 500 || delRoRes.contentType.includes('application/json'),
            `Delete on 0555 folder returned non-JSON: ${delRoRes.status} ${delRoRes.rawText}`,
          );
          const healthDuringFault = await api.request('GET', '/api/health');
          assert.equal(healthDuringFault.status, 200, 'Server health must remain 200 after EACCES faults');

          // 3) Restore `0755` permissions and confirm `POST /api/acquisitions/:id/retry` completes with exact SHA-256!
          chmodSync(roDownloadsDir, 0o755);
          chmodSync(roFilmDir, 0o755);

          const retryRes = await api.authed('POST', `/api/acquisitions/${permAcqId}/retry`);
          assert.equal(retryRes.status, 200, `Retry after chmod 0755: ${retryRes.rawText}`);

          let completedAfterChmod = false;
          for (let i = 0; i < 50; i += 1) {
            const cur = await api.authed('GET', `/api/acquisitions/${permAcqId}`);
            if (cur.json?.state === 'completed') {
              completedAfterChmod = true;
              break;
            }
            await sleep(100);
          }
          assert.ok(completedAfterChmod, 'Retried acquisition must complete once 0755 permissions are restored');

          const dlFiles = findFilesRecursive(roDownloadsDir).filter((p) =>
            p.endsWith('perm-recovery.mkv'),
          );
          assert.equal(dlFiles.length, 1);
          assert.equal(sha256Hex(readFileSync(dlFiles[0])), expectedPermSha256);

          return '0555 EACCES download->failed cleanly (health=200), chmod 0755 restored -> retry completed with exact SHA-256';
        } finally {
          try {
            chmodSync(roDownloadsDir, 0o755);
          } catch {
            // Ignore
          }
          try {
            chmodSync(roFilmDir, 0o755);
          } catch {
            // Ignore
          }
          await api.authed('PUT', '/api/settings/downloads', {
            body: {
              download_root: downloadsDir,
              max_concurrent: 4,
              speed_limit_kib: null,
              segments_per_file: 4,
              max_reassign_kib: 256,
              auto_speed_up: false,
            },
          });
        }
      },
    );

    // ========================================================================
    // Scenario 8: 50-Request Mixed Read/Write Concurrency + Slow WS Backpressure
    // ========================================================================
    await runScenario(
      8,
      '50-Request Mixed Read/Write Concurrency + Paused TCP WebSocket Backpressure Storm',
      async () => {
        // Open 4 healthy `/api/ws` consumers + 1 raw TCP `.pause()`d stalled `/api/ws` consumer (5 total!)
        const healthySockets = [];
        let pausedClient = null;

        try {
          for (let i = 0; i < 4; i += 1) {
            const ws = await openWsSession(mainServer.wsUrl, api.getCookie());
            ws.send({ type: 'subscribe', topic: 'acquisition' });
            ws.send({ type: 'subscribe', topic: 'settings' });
            ws.send({ type: 'subscribe', topic: 'provider' });
            await ws.waitForFrame(
              (f) => f.type === 'subscribed' && f.topic === 'acquisition',
              `healthy-ws-${i}:subscribed:acquisition`,
            );
            await ws.waitForFrame(
              (f) => f.type === 'subscribed' && f.topic === 'settings',
              `healthy-ws-${i}:subscribed:settings`,
            );
            healthySockets.push(ws);
          }

          pausedClient = await openPausedTcpWsClient({
            port: mainServer.port,
            cookie: api.getCookie(),
            topics: ['acquisition', 'settings', 'provider'],
          });
          assert.equal(pausedClient.isPaused(), true, 'Stalled TCP WS socket must be paused');

          // Build 50 concurrent authenticated mixed read/write HTTP operations (34 reads + 16 writes)
          const operations = [];
          const readRoutes = [
            '/api/library/movies',
            '/api/library/series',
            '/api/acquisitions',
            '/api/plugin-instances',
            '/api/arr/tasks',
            '/api/system/storage',
            '/api/settings/downloads',
            '/api/arr/config/quality-profiles',
            '/api/auth/me',
          ];
          for (let i = 0; i < 34; i += 1) {
            const route = readRoutes[i % readRoutes.length];
            operations.push({
              kind: 'read',
              label: `GET ${route}`,
              exec: () => api.authed('GET', route),
            });
          }

          // 8 tag creation writes
          for (let i = 0; i < 8; i += 1) {
            operations.push({
              kind: 'write',
              label: `POST /api/arr/config/tags#${i}`,
              exec: () =>
                api.authed('POST', '/api/arr/config/tags?library=radarr', {
                  body: { label: `chaos-storm-tag-${i}` },
                }),
            });
          }

          // 4 settings writes (emits `SettingsChanged` on EventBus to all 5 WS clients!)
          for (let i = 0; i < 4; i += 1) {
            operations.push({
              kind: 'write',
              label: `PUT /api/settings/downloads#${i}`,
              exec: () =>
                api.authed('PUT', '/api/settings/downloads', {
                  body: {
                    download_root: downloadsDir,
                    max_concurrent: 4,
                    speed_limit_kib: null,
                    segments_per_file: 4,
                    max_reassign_kib: 256 + i * 64,
                    auto_speed_up: false,
                  },
                }),
            });
          }

          // 4 live acquisition create writes (emits `AcquisitionChanged` on EventBus to all 5 WS clients!)
          for (let i = 0; i < 4; i += 1) {
            operations.push({
              kind: 'write',
              label: `POST /api/acquisitions#storm-${i}`,
              exec: () =>
                api.authed('POST', '/api/acquisitions', {
                  body: { url: `${upstream.baseUrl}/chaos/storm-${i}.mkv` },
                }),
            });
          }

          assert.equal(operations.length, 50, 'Expected exact 50 concurrent mixed operations');

          const stormStart = performance.now();
          const outcomes = await Promise.all(
            operations.map(async (op) => {
              const t0 = performance.now();
              const res = await op.exec();
              const latencyMs = performance.now() - t0;
              return { kind: op.kind, label: op.label, status: res.status, latencyMs };
            }),
          );
          const wallMs = Number((performance.now() - stormStart).toFixed(1));

          const okResponses = outcomes.filter((o) => o.status >= 200 && o.status < 300);
          assert.equal(
            okResponses.length,
            50,
            `Expected 50/50 2xx responses during mixed concurrency storm, got ${okResponses.length}/50: ${JSON.stringify(outcomes.filter((o) => o.status >= 300))}`,
          );

          const sortedLatencies = outcomes.map((o) => o.latencyMs).sort((a, b) => a - b);
          const p50Ms = Number(percentile(sortedLatencies, 50).toFixed(2));
          const p95Ms = Number(percentile(sortedLatencies, 95).toFixed(2));
          const maxMs = Number(sortedLatencies.at(-1).toFixed(2));
          assert.ok(
            p95Ms < 250,
            `50-request mixed read/write storm p95 (${p95Ms} ms) exceeded 250 ms budget!`,
          );

          // Confirm all 4 healthy `/api/ws` consumers received live `events` frames without stalling!
          for (let i = 0; i < healthySockets.length; i += 1) {
            await healthySockets[i].waitForFrame(
              (f) =>
                f.type === 'events' &&
                (f.topic === 'acquisition' || f.topic === 'settings') &&
                Array.isArray(f.items) &&
                f.items.length >= 1,
              `healthy-ws-${i}:live-events`,
              8000,
            );
          }

          assert.equal(pausedClient.isPaused(), true, 'Paused TCP socket remained paused throughout storm');
          const rssMiB = readProcRssMiB(mainServer.child.pid);
          const healthAfterStorm = await api.request('GET', '/api/health');
          assert.equal(healthAfterStorm.status, 200);

          return `50/50 HTTP 2xx (34R/16W) in ${wallMs} ms wall (p50=${p50Ms} ms, p95=${p95Ms} ms < 250 ms, max=${maxMs} ms, VmRSS=${rssMiB ?? 'n/a'} MiB); 4/4 healthy WS clients received events despite paused TCP peer`;
        } finally {
          if (pausedClient) pausedClient.close();
          for (const ws of healthySockets) ws.close();
        }
      },
    );

    assert.deepEqual(
      diagnostics,
      [],
      `Expected 0 backend chaos diagnostics after Phase 2 fixes, got: ${JSON.stringify(diagnostics)}`,
    );

    const totalSuiteMs = Number((performance.now() - suiteStarted).toFixed(1));
    console.log('\n======================================================================');
    console.log('FLASHARR v3.0.0 CHAOS, FAULT-INJECTION & CRASH-RECOVERY: 8/8 PASSED');
    console.log('======================================================================');
    console.log(
      JSON.stringify(
        {
          binary: binPath,
          total_suite_ms: totalSuiteMs,
          scenarios: results,
          diagnostics,
        },
        null,
        2,
      ),
    );
  } finally {
    for (const dir of chmodRestoreDirs) {
      try {
        if (existsSync(dir)) chmodSync(dir, 0o755);
      } catch {
        // Ignore cleanup chmod error
      }
    }
    for (const inst of trackedChildren) {
      await stopFlasharr(inst, 3000);
    }
    await upstream.close();
    rmSync(tempRoot, { recursive: true, force: true });
  }
}

main().catch((err) => {
  console.error(`\n[v3-chaos-fault-test] SUITE FAILED: ${err?.stack ?? err}`);
  process.exit(1);
});
