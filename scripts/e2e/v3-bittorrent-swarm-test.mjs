#!/usr/bin/env node
/**
 * Flasharr v3.0.0 — Native BitTorrent Peer Swarm & Autonomous *arr Pipeline E2E Suite
 *
 * Pure Node 22 built-in (`node:net`, `node:http`, `node:crypto`, `node:fs`, `node:zlib`)
 * zero-dependency end-to-end evaluation against the compiled `flasharr` binary (`librqbit 9.1.0`):
 *
 *   - Deterministic Bencode encoder/decoder + Multi-Piece BitTorrent v1 `.torrent` builder
 *     (`32 KiB` pieces across `512 KiB`–`1 MiB` binary-valid `3840x2160 HEVC` / `1920x1080 HEVC`
 *     Matroska `EBML` containers)
 *   - Local HTTP Tracker (`GET /announce` returning compact BEP-23 IPv4 peer list) +
 *     `.torrent` file server (`GET /torrents/<slug>.torrent`, `application/x-bittorrent`)
 *   - Local TCP BitTorrent Peer Wire Protocol Seeder (`127.0.0.1:0`) implementing:
 *       * BEP-3 Handshake (`19` + `"BitTorrent protocol"` + `reserved[5] |= 0x10`),
 *         `bitfield`, `interested` -> `unchoke`, `request` -> `piece` (`16 KiB` blocks)
 *       * BEP-10 Extension Protocol (`id=20, ext_id=0` directional `ut_metadata` ID mapping)
 *       * BEP-9 `ut_metadata` (`msg_type=0` request -> `msg_type=1` bencoded header + raw
 *         `16 KiB` `info` slice) for 100% offline `magnet:` metadata resolution over loopback TCP
 *       * Configurable per-block throttle pacing & one-shot piece `#0` byte-flip corruption
 *
 * Evaluates 5 End-to-End Live BitTorrent Swarm Scenarios:
 *   1. Zero-Config Direct `magnet:` URI Swarm Transfer (`BEP-9 ut_metadata` + Multi-Piece `BEP-3` + `/api/ws` Progress)
 *   2. Info-Hash Deduplication (`409 Conflict`) & Throttled Torrent Pause / Resume / Cancel Lifecycle
 *   3. Autonomous Embedded Radarr `MissingMoviesSearch` -> Torznab `.torrent` Grab -> BitTorrent Swarm Transfer
 *      -> Hardlink Auto-Import (`nlink >= 2`) -> `MediaProbe` (`3840x2160 HEVC`) -> Bazarr `VI` `.srt` -> Jellyfin Webhook
 *   4. Autonomous Embedded Sonarr `RssSync` -> Episode `.torrent` Swarm Transfer -> `/tv` Hardlink Auto-Import
 *      & `rss_seen` 2nd-Pass Deduplication (`0` duplicate grabs)
 *   5. Corrupt SHA-1 Piece `#0` Injection & `librqbit` Hash Rejection / Reconnect Retry Recovery (`100% SHA-256`)
 *
 * Usage:
 *   FLASHARR_BIN=/path/to/flasharr node scripts/e2e/v3-bittorrent-swarm-test.mjs
 */

import assert from 'node:assert/strict';
import { execFileSync, spawn } from 'node:child_process';
import { createHash } from 'node:crypto';
import {
  accessSync,
  constants as fsConstants,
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
const ADMIN_PASS = 'flasharr-v3-bt-swarm-e2e-password-2026';
const TORZNAB_API_KEY = 'torznab-bt-swarm-key-7744';
const SUBDL_API_KEY = 'subdl-bt-swarm-key-8855';
const JELLYFIN_TOKEN = 'jellyfin-bt-swarm-token-9966';
const TMDB_OFFLINE_KEY = 'tmdb-bt-swarm-offline-key-1122';
const VIET_SRT_LINE = 'Xin chào thế giới — Phụ đề Tiếng Việt chuẩn UTF-8';

const PIECE_LENGTH_32K = 32 * 1024; // 32,768 bytes (2 x 16 KiB BEP-3 blocks per piece)
const UT_METADATA_CHUNK = 16 * 1024; // 16,384 bytes per BEP-9 slice

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

function sha256Hex(buf) {
  return createHash('sha256').update(buf).digest('hex');
}

function sha1Buf(buf) {
  return createHash('sha1').update(buf).digest();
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
// 1. Pure Node 22 Deterministic Bencode Encoder / Decoder + Multi-Piece Builder
// ============================================================================

/**
 * Encodes numbers/BigInts, Buffers/Uint8Arrays, UTF-8 strings, Arrays, and plain
 * Objects (with keys strictly sorted in raw UTF-8 byte order per BEP-3).
 */
function bencode(value) {
  if (typeof value === 'number' || typeof value === 'bigint') {
    const intStr = typeof value === 'bigint' ? value.toString() : String(Math.trunc(value));
    return Buffer.from(`i${intStr}e`, 'ascii');
  }
  if (Buffer.isBuffer(value) || value instanceof Uint8Array) {
    const raw = Buffer.isBuffer(value) ? value : Buffer.from(value);
    return Buffer.concat([Buffer.from(`${raw.length}:`, 'ascii'), raw]);
  }
  if (typeof value === 'string') {
    const utf8 = Buffer.from(value, 'utf8');
    return Buffer.concat([Buffer.from(`${utf8.length}:`, 'ascii'), utf8]);
  }
  if (Array.isArray(value)) {
    const parts = [Buffer.from('l', 'ascii')];
    for (const item of value) {
      parts.push(bencode(item));
    }
    parts.push(Buffer.from('e', 'ascii'));
    return Buffer.concat(parts);
  }
  if (value && typeof value === 'object') {
    const keys = Object.keys(value)
      .filter((k) => value[k] !== undefined && value[k] !== null)
      .sort((a, b) => Buffer.compare(Buffer.from(a, 'utf8'), Buffer.from(b, 'utf8')));
    const parts = [Buffer.from('d', 'ascii')];
    for (const k of keys) {
      parts.push(bencode(k), bencode(value[k]));
    }
    parts.push(Buffer.from('e', 'ascii'));
    return Buffer.concat(parts);
  }
  throw new TypeError(`Unsupported bencode value type: ${typeof value}`);
}

/**
 * Decodes one bencoded value starting at `offset`, returning `{ value, nextOffset }`.
 * Byte strings decode as `Buffer`; dictionary keys decode as UTF-8 `string`.
 * Returning `nextOffset` allows BEP-9 `ut_metadata` frames (`<bencoded-dict><raw-slice>`)
 * to parse cleanly without choking on trailing raw metadata bytes.
 */
function bdecode(buf, offset = 0) {
  assert.ok(offset < buf.length, `bdecode unexpected EOF at offset ${offset}/${buf.length}`);
  const tag = buf[offset];

  // Integer: i<digits>e
  if (tag === 0x69 /* 'i' */) {
    const end = buf.indexOf(0x65 /* 'e' */, offset + 1);
    assert.ok(end > offset + 1, 'Malformed bencode integer');
    const numStr = buf.subarray(offset + 1, end).toString('ascii');
    const parsed = Number(numStr);
    assert.ok(Number.isFinite(parsed), `Invalid bencode integer "${numStr}"`);
    return { value: parsed, nextOffset: end + 1 };
  }

  // List: l...e
  if (tag === 0x6c /* 'l' */) {
    const list = [];
    let pos = offset + 1;
    while (pos < buf.length && buf[pos] !== 0x65 /* 'e' */) {
      const elem = bdecode(buf, pos);
      list.push(elem.value);
      pos = elem.nextOffset;
    }
    assert.ok(pos < buf.length && buf[pos] === 0x65, 'Unterminated bencode list');
    return { value: list, nextOffset: pos + 1 };
  }

  // Dictionary: d...e
  if (tag === 0x64 /* 'd' */) {
    const dict = {};
    let pos = offset + 1;
    while (pos < buf.length && buf[pos] !== 0x65 /* 'e' */) {
      const keyNode = bdecode(buf, pos);
      assert.ok(Buffer.isBuffer(keyNode.value), 'Bencode dictionary key must be a byte string');
      const keyStr = keyNode.value.toString('utf8');
      const valNode = bdecode(buf, keyNode.nextOffset);
      dict[keyStr] = valNode.value;
      pos = valNode.nextOffset;
    }
    assert.ok(pos < buf.length && buf[pos] === 0x65, 'Unterminated bencode dictionary');
    return { value: dict, nextOffset: pos + 1 };
  }

  // Byte string: <len>:<bytes>
  if (tag >= 0x30 && tag <= 0x39) {
    const colon = buf.indexOf(0x3a /* ':' */, offset);
    assert.ok(colon > offset, 'Malformed bencode byte-string length');
    const byteLen = Number(buf.subarray(offset, colon).toString('ascii'));
    assert.ok(Number.isInteger(byteLen) && byteLen >= 0, 'Invalid bencode byte-string length');
    const start = colon + 1;
    const end = start + byteLen;
    assert.ok(end <= buf.length, `Bencode byte-string truncated (${end} > ${buf.length})`);
    return { value: Buffer.from(buf.subarray(start, end)), nextOffset: end };
  }

  throw new Error(`Invalid bencode prefix byte 0x${tag.toString(16)} at offset ${offset}`);
}

function verifyBencodeSelfTest() {
  const sampleInfo = {
    name: 'Test.2026.2160p.HEVC.mkv',
    length: 524288,
    'piece length': 32768,
    pieces: Buffer.alloc(40, 0xab),
  };
  const encoded = bencode(sampleInfo);
  // Verify lexicographical key order: length -> name -> piece length -> pieces
  assert.ok(
    encoded.toString('latin1').startsWith('d6:lengthi524288e4:name24:Test.2026.2160p.HEVC.mkv12:piece lengthi32768e6:pieces40:'),
    'Bencode dictionary keys must be sorted in strict raw UTF-8 byte order',
  );
  const { value: decoded, nextOffset } = bdecode(encoded, 0);
  assert.equal(nextOffset, encoded.length);
  assert.equal(decoded.length, 524288);
  assert.equal(decoded['piece length'], 32768);
  assert.equal(decoded.name.toString('utf8'), 'Test.2026.2160p.HEVC.mkv');
  assert.equal(decoded.pieces.length, 40);
}

/**
 * Builds a deterministic BitTorrent v1 single-file multi-piece torrent artifact,
 * computing per-piece SHA-1 digests, raw `infoBytes`, 20-byte `infoHash`, `.torrent`
 * file bytes, BEP-3 full-seeder `bitfield`, and `magnet:` URI.
 */
function buildMultiPieceTorrent({
  slug,
  fileName,
  payload,
  pieceLength = PIECE_LENGTH_32K,
  announceUrl,
  blockDelayMs = 0,
  injectCorruptPiece0Once = false,
}) {
  assert.ok(payload.length > pieceLength, 'Payload must span multiple BitTorrent pieces');
  const numPieces = Math.ceil(payload.length / pieceLength);
  const pieceHashes = [];
  for (let idx = 0; idx < numPieces; idx += 1) {
    const start = idx * pieceLength;
    const end = Math.min(start + pieceLength, payload.length);
    pieceHashes.push(sha1Buf(payload.subarray(start, end)));
  }
  const piecesConcat = Buffer.concat(pieceHashes);
  assert.equal(piecesConcat.length, numPieces * 20);

  const infoDict = {
    length: payload.length,
    name: fileName,
    'piece length': pieceLength,
    pieces: piecesConcat,
  };
  const infoBytes = bencode(infoDict);
  const infoHash = sha1Buf(infoBytes);
  const infoHashHex = infoHash.toString('hex');

  const torrentBytes = bencode({
    announce: announceUrl,
    'created by': 'Flasharr-v3-Swarm-E2E',
    'creation date': 1765929600,
    info: infoDict,
  });

  // Verify embedded `info` dict in `.torrent` hashes to exact same `infoHashHex`
  assert.ok(
    torrentBytes.includes(infoBytes),
    'Encoded .torrent must embed exact deterministic infoBytes slice',
  );

  // Full seeder bitfield (`1` for `0..numPieces-1`, `0` for trailing spare bits)
  const bitfield = Buffer.alloc(Math.ceil(numPieces / 8), 0);
  for (let i = 0; i < numPieces; i += 1) {
    bitfield[i >> 3] |= 1 << (7 - (i & 7));
  }

  const magnetUri = `magnet:?xt=urn:btih:${infoHashHex}&dn=${encodeURIComponent(fileName)}&tr=${encodeURIComponent(announceUrl)}`;

  return {
    slug,
    fileName,
    payload,
    expectedSha256: sha256Hex(payload),
    pieceLength,
    numPieces,
    infoBytes,
    infoHash,
    infoHashHex,
    torrentBytes,
    bitfield,
    magnetUri,
    torrentUrl: announceUrl.replace(/\/announce$/, `/torrents/${slug}.torrent`),
    blockDelayMs,
    injectCorruptPiece0Once,
    stats: {
      trackerAnnounces: 0,
      torrentFileFetches: 0,
      handshakes: 0,
      bep10Handshakes: 0,
      utMetadataRequests: 0,
      utMetadataResponses: 0,
      interestedCount: 0,
      blockRequests: 0,
      bytesServed: 0,
      blocksDelivered: 0,
      uniquePiecesServed: new Set(),
      piece0Requests: 0,
      corruptPiece0Injected: 0,
      honestPiece0Deliveries: 0,
    },
  };
}

// ============================================================================
// 2. Synthetic Matroska (`EBML`) 3840x2160 / 1920x1080 HEVC & PKZIP Builders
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
  exactTotalBytes = 524288,
  seed = 0x5a,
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

  const overhead = ebmlHeader.length + 4 + 4 + tracks.length + 4 + 4;
  assert.ok(exactTotalBytes > overhead, 'exactTotalBytes must exceed EBML header overhead');
  const payloadLen = exactTotalBytes - overhead;
  const payload = Buffer.allocUnsafe(payloadLen);
  for (let i = 0; i < payloadLen; i += 1) {
    payload[i] = (Math.imul(i + 1, 2654435761) ^ (i >>> 9) ^ Math.imul(seed, 131)) & 0xff;
  }
  const cluster = ebmlEl4([0x1f, 0x43, 0xb6, 0x75], payload);
  const segment = ebmlEl4([0x18, 0x53, 0x80, 0x67], Buffer.concat([tracks, cluster]));
  const full = Buffer.concat([ebmlHeader, segment]);
  assert.equal(full.length, exactTotalBytes, 'Exact synthetic MKV byte length mismatch');
  return full;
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
  centralHeader.writeUInt32LE(crc, 16);
  centralHeader.writeUInt32LE(compressed.length, 20);
  centralHeader.writeUInt32LE(contentBuf.length, 24);
  centralHeader.writeUInt16LE(nameBuf.length, 28);
  centralHeader.writeUInt32LE(0, 42);
  nameBuf.copy(centralHeader, 46);

  const eocd = Buffer.alloc(22);
  eocd.writeUInt32LE(0x06054b50, 0);
  eocd.writeUInt16LE(1, 8);
  eocd.writeUInt16LE(1, 10);
  eocd.writeUInt32LE(centralHeader.length, 12);
  eocd.writeUInt32LE(centralOffset, 16);

  return Buffer.concat([localHeader, compressed, centralHeader, eocd]);
}

// ============================================================================
// 3. TCP BitTorrent Wire Protocol Seeder (`BEP-3` + `BEP-10` + `BEP-9`)
//    + HTTP Tracker (`/announce` + `/torrents/*.torrent`) + Upstream Mocks
// ============================================================================

function decodePercentBytes(encoded) {
  const bytes = [];
  for (let i = 0; i < encoded.length; i += 1) {
    const ch = encoded.charCodeAt(i);
    if (ch === 0x25 /* '%' */ && i + 2 < encoded.length) {
      const hex = encoded.slice(i + 1, i + 3);
      if (/^[0-9a-fA-F]{2}$/.test(hex)) {
        bytes.push(parseInt(hex, 16));
        i += 2;
        continue;
      }
    } else if (ch === 0x2b /* '+' */) {
      bytes.push(0x20);
      continue;
    }
    bytes.push(ch & 0xff);
  }
  return Buffer.from(bytes);
}

function extractRawQueryBytes(rawUrl, key) {
  const qIdx = rawUrl.indexOf('?');
  if (qIdx < 0) return null;
  const query = rawUrl.slice(qIdx + 1);
  for (const part of query.split('&')) {
    const eq = part.indexOf('=');
    const k = eq >= 0 ? part.slice(0, eq) : part;
    if (k === key) {
      const rawVal = eq >= 0 ? part.slice(eq + 1) : '';
      return decodePercentBytes(rawVal);
    }
  }
  return null;
}

function buildBtWireFrame(msgId, payloadBuf = Buffer.alloc(0)) {
  const frame = Buffer.allocUnsafe(4 + 1 + payloadBuf.length);
  frame.writeUInt32BE(1 + payloadBuf.length, 0);
  frame[4] = msgId;
  if (payloadBuf.length > 0) {
    payloadBuf.copy(frame, 5);
  }
  return frame;
}

function buildBtExtendedFrame(extId, payloadBuf) {
  const frame = Buffer.allocUnsafe(4 + 2 + payloadBuf.length);
  frame.writeUInt32BE(2 + payloadBuf.length, 0);
  frame[4] = 20; // BEP-10 Extended message ID
  frame[5] = extId;
  payloadBuf.copy(frame, 6);
  return frame;
}

function buildBtHandshake(infoHash, peerIdBuf) {
  const proto = Buffer.from('BitTorrent protocol', 'ascii');
  const reserved = Buffer.from([0, 0, 0, 0, 0, 0x10, 0, 0]); // BEP-10 bit enabled (`reserved[5] |= 0x10`)
  return Buffer.concat([Buffer.from([19]), proto, reserved, infoHash, peerIdBuf]);
}

/**
 * Starts a TCP BitTorrent Peer Wire Protocol listener on `127.0.0.1:0`.
 * Supports multiple listeners (`Peer A`, `Peer B`) sharing the same `torrentsByHash`
 * swarm state so peer-disconnect retries in `librqbit` can immediately fail over to
 * a sibling swarm peer without waiting on single-peer exponential backoff.
 */
async function startBtTcpSeederPeer(torrentsByHash, peerIdAscii) {
  const peerIdBuf = Buffer.from(peerIdAscii, 'ascii');
  assert.equal(peerIdBuf.length, 20, 'Seeder peer_id must be 20 bytes');

  const sockets = new Set();

  const server = net.createServer((socket) => {
    sockets.add(socket);
    socket.setNoDelay(true);

    let rxBuf = Buffer.alloc(0);
    let handshakeDone = false;
    let torrent = null;
    // librqbit advertises `MY_EXTENDED_UT_METADATA = 3` in its BEP-10 handshake;
    // updated dynamically from `extDict.m.ut_metadata` upon receiving `ext_id = 0`.
    let peerUtMetadataId = 3;
    let sendChain = Promise.resolve();

    const enqueueWrite = (buf, delayMs = 0, onDelivered = null) => {
      sendChain = sendChain
        .then(async () => {
          if (delayMs > 0) {
            await sleep(delayMs);
          }
          if (!socket.destroyed && socket.writable) {
            socket.write(buf);
            if (onDelivered) onDelivered();
          }
        })
        .catch(() => {});
    };

    socket.on('data', (chunk) => {
      rxBuf = rxBuf.length === 0 ? chunk : Buffer.concat([rxBuf, chunk]);

      try {
        while (true) {
          if (!handshakeDone) {
            if (rxBuf.length < 68) break;
            const pstrlen = rxBuf[0];
            const pstr = rxBuf.subarray(1, 20).toString('ascii');
            if (pstrlen !== 19 || pstr !== 'BitTorrent protocol') {
              socket.destroy();
              return;
            }
            const peerReserved = Buffer.from(rxBuf.subarray(20, 28));
            const peerSupportsExtended = (peerReserved[5] & 0x10) !== 0;
            const infoHash = Buffer.from(rxBuf.subarray(28, 48));
            const infoHashHex = infoHash.toString('hex');
            rxBuf = rxBuf.subarray(68);
            handshakeDone = true;

            torrent = torrentsByHash.get(infoHashHex);
            if (!torrent) {
              socket.destroy();
              return;
            }
            torrent.stats.handshakes += 1;
            if (peerSupportsExtended) {
              torrent.stats.bep10Handshakes += 1;
            }

            // 1) Send 68-byte BEP-3 + BEP-10 Handshake
            enqueueWrite(buildBtHandshake(torrent.infoHash, peerIdBuf));

            // 2) Send BEP-10 Extended Handshake (`id=20, ext_id=0`) advertising `ut_metadata=1` + `metadata_size`
            if (peerSupportsExtended) {
              const extHsBytes = bencode({
                m: { ut_metadata: 1 },
                metadata_size: torrent.infoBytes.length,
                v: 'FlasharrSwarmSeeder/3.0',
              });
              enqueueWrite(buildBtExtendedFrame(0, extHsBytes));
            }

            // 3) Send full seeder `bitfield` (`id=5`) + proactive `unchoke` (`id=1`)
            enqueueWrite(buildBtWireFrame(5, torrent.bitfield));
            enqueueWrite(buildBtWireFrame(1));
            continue;
          }

          if (rxBuf.length < 4) break;
          const msgLen = rxBuf.readUInt32BE(0);
          if (msgLen === 0) {
            // Keep-alive frame
            rxBuf = rxBuf.subarray(4);
            continue;
          }
          if (msgLen > 2 * 1024 * 1024) {
            socket.destroy();
            return;
          }
          if (rxBuf.length < 4 + msgLen) break;

          const msgId = rxBuf[4];
          const payload = Buffer.from(rxBuf.subarray(5, 4 + msgLen));
          rxBuf = rxBuf.subarray(4 + msgLen);

          if (msgId === 2 /* Interested */) {
            torrent.stats.interestedCount += 1;
            enqueueWrite(buildBtWireFrame(1 /* Unchoke */));
          } else if (msgId === 6 /* Request */) {
            if (payload.length !== 12) {
              socket.destroy();
              return;
            }
            const index = payload.readUInt32BE(0);
            const begin = payload.readUInt32BE(4);
            const length = payload.readUInt32BE(8);
            const globalOffset = index * torrent.pieceLength + begin;
            if (
              length === 0 ||
              length > 65536 ||
              globalOffset < 0 ||
              globalOffset + length > torrent.payload.length
            ) {
              socket.destroy();
              return;
            }

            const block = Buffer.from(
              torrent.payload.subarray(globalOffset, globalOffset + length),
            );
            torrent.stats.blockRequests += 1;
            torrent.stats.bytesServed += length;
            torrent.stats.uniquePiecesServed.add(index);

            if (index === 0 && begin === 0) {
              torrent.stats.piece0Requests += 1;
              if (torrent.injectCorruptPiece0Once && torrent.stats.corruptPiece0Injected === 0) {
                // Deliberately corrupt the first 64 bytes of piece #0 on its first delivery
                // so SHA-1 validation in librqbit fails and triggers peer disconnect + retry!
                for (let k = 0; k < Math.min(64, block.length); k += 1) {
                  block[k] ^= 0xff;
                }
                torrent.stats.corruptPiece0Injected = 1;
              } else {
                torrent.stats.honestPiece0Deliveries += 1;
              }
            }

            const piecePayload = Buffer.allocUnsafe(8 + block.length);
            piecePayload.writeUInt32BE(index, 0);
            piecePayload.writeUInt32BE(begin, 4);
            block.copy(piecePayload, 8);
            enqueueWrite(buildBtWireFrame(7 /* Piece */, piecePayload), torrent.blockDelayMs, () => {
              torrent.stats.blocksDelivered += 1;
            });
          } else if (msgId === 20 /* BEP-10 Extended */) {
            if (payload.length < 2) continue;
            const extId = payload[0];
            const extBody = payload.subarray(1);
            if (extId === 0) {
              // Peer's BEP-10 Extended Handshake
              const { value: extDict } = bdecode(extBody, 0);
              const advertisedId = extDict?.m?.ut_metadata;
              if (typeof advertisedId === 'number' && advertisedId > 0) {
                peerUtMetadataId = advertisedId;
              }
            } else if (extId === 1) {
              // BEP-9 `ut_metadata` request directed to our advertised `ut_metadata = 1`
              const { value: reqDict } = bdecode(extBody, 0);
              const msgType = Number(reqDict?.msg_type ?? -1);
              const metaPiece = Number(reqDict?.piece ?? 0);
              if (msgType === 0) {
                torrent.stats.utMetadataRequests += 1;
                const sliceStart = metaPiece * UT_METADATA_CHUNK;
                const sliceEnd = Math.min(sliceStart + UT_METADATA_CHUNK, torrent.infoBytes.length);
                if (sliceStart < 0 || sliceStart >= torrent.infoBytes.length) {
                  const rejectBytes = bencode({ msg_type: 2, piece: metaPiece });
                  enqueueWrite(buildBtExtendedFrame(peerUtMetadataId, rejectBytes));
                } else {
                  const headerBytes = bencode({
                    msg_type: 1,
                    piece: metaPiece,
                    total_size: torrent.infoBytes.length,
                  });
                  const rawInfoSlice = torrent.infoBytes.subarray(sliceStart, sliceEnd);
                  enqueueWrite(
                    buildBtExtendedFrame(
                      peerUtMetadataId,
                      Buffer.concat([headerBytes, rawInfoSlice]),
                    ),
                  );
                  torrent.stats.utMetadataResponses += 1;
                }
              }
            }
          }
        }
      } catch {
        socket.destroy();
      }
    });

    socket.on('error', () => {});
    socket.on('close', () => {
      sockets.delete(socket);
    });
  });

  await new Promise((resolve, reject) => {
    server.once('error', reject);
    server.listen(0, '127.0.0.1', resolve);
  });
  const addr = server.address();
  const port = typeof addr === 'object' && addr ? addr.port : 0;

  return {
    port,
    close: async () => {
      for (const s of sockets) {
        s.destroy();
      }
      await new Promise((resolve) => server.close(() => resolve()));
    },
  };
}

/**
 * Starts the unified local HTTP service hosting:
 *   - BitTorrent HTTP Tracker `GET /announce`
 *   - `.torrent` artifacts `GET /torrents/<slug>.torrent`
 *   - Torznab XML Indexer & RSS feed `GET /torznab/api`
 *   - Subdl Vietnamese/English `.zip` subtitle provider (`/api/v1/subtitles`, `/subtitle/*.zip`)
 *   - Jellyfin webhook receiver (`GET /System/Info`, `POST /Library/Media/Updated`)
 */
async function startSwarmHttpAndMockServices({ seederPorts }) {
  const torrentsByHash = new Map();
  const torrentsBySlug = new Map();

  const viSrtBytes = Buffer.from(
    `\uFEFF1\r\n00:00:01,000 --> 00:00:05,000\r\n${VIET_SRT_LINE}\r\n`,
    'utf8',
  );
  const enSrtBytes = Buffer.from(
    '1\n00:00:01,000 --> 00:00:05,000\nEnglish subtitle line.\n',
    'utf8',
  );
  const viZipBytes = buildSingleFileZip('Subtitles.vi.srt', viSrtBytes);
  const enZipBytes = buildSingleFileZip('Subtitles.en.srt', enSrtBytes);

  const mockState = {
    // Controls which items `/torznab/api` exposes for RSS vs Movie search
    rssEnabledForSeverance: false,
    torznabCapsHits: 0,
    torznabMovieSearchHits: 0,
    torznabTvSearchHits: 0,
    torznabRssHits: 0,
    subdlSearches: [],
    viZipDownloads: 0,
    enZipDownloads: 0,
    jellyfinInfoHits: 0,
    jellyfinUpdates: [],
  };

  const sendJson = (res, status, obj) => {
    const body = Buffer.from(JSON.stringify(obj), 'utf8');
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

  const server = http.createServer(async (req, res) => {
    try {
      const rawUrl = req.url ?? '/';
      const parsed = new URL(rawUrl, `http://${req.headers.host ?? '127.0.0.1'}`);
      const pathname = parsed.pathname;

      // ---- 1) BitTorrent HTTP Tracker `GET /announce` ----------------------
      if (pathname === '/announce' && req.method === 'GET') {
        const rawHash = extractRawQueryBytes(rawUrl, 'info_hash');
        if (!rawHash || rawHash.length !== 20) {
          const failure = bencode({ 'failure reason': 'Invalid or missing 20-byte info_hash' });
          res.writeHead(200, {
            'Content-Type': 'text/plain',
            'Content-Length': String(failure.length),
          });
          res.end(failure);
          return;
        }
        const infoHashHex = rawHash.toString('hex');
        const torrent = torrentsByHash.get(infoHashHex);
        if (!torrent) {
          const failure = bencode({ 'failure reason': `Unknown info_hash ${infoHashHex}` });
          res.writeHead(200, {
            'Content-Type': 'text/plain',
            'Content-Length': String(failure.length),
          });
          res.end(failure);
          return;
        }
        torrent.stats.trackerAnnounces += 1;

        // For corrupt-piece recovery (Scenario 5), return both swarm peers so librqbit
        // immediately fails over to the healthy peer port upon disconnecting the bad peer;
        // for Scenarios 1–4, return single peer port [0] for deterministic per-peer pacing.
        const activePorts = torrent.injectCorruptPiece0Once ? seederPorts : [seederPorts[0]];
        const compactPeers = Buffer.concat(
          activePorts.map((p) => Buffer.from([127, 0, 0, 1, (p >> 8) & 0xff, p & 0xff])),
        );
        const trackerBody = bencode({
          complete: activePorts.length,
          incomplete: 0,
          interval: 10,
          'min interval': 5,
          peers: compactPeers,
        });
        res.writeHead(200, {
          'Content-Type': 'text/plain',
          'Content-Length': String(trackerBody.length),
        });
        res.end(trackerBody);
        return;
      }

      // ---- 2) `.torrent` File Hosting `GET /torrents/<slug>.torrent` -------
      if (pathname.startsWith('/torrents/') && pathname.endsWith('.torrent') && req.method === 'GET') {
        const slug = pathname.slice('/torrents/'.length, -'.torrent'.length);
        const torrent = torrentsBySlug.get(slug);
        if (!torrent) {
          sendJson(res, 404, { error: `Unknown torrent slug ${slug}` });
          return;
        }
        torrent.stats.torrentFileFetches += 1;
        res.writeHead(200, {
          'Content-Type': 'application/x-bittorrent',
          'Content-Length': String(torrent.torrentBytes.length),
          'Content-Disposition': `attachment; filename="${slug}.torrent"`,
        });
        res.end(torrent.torrentBytes);
        return;
      }

      // ---- 3) Torznab XML Indexer & RSS Feed `GET /torznab/api` ------------
      if (pathname === '/torznab/api' && req.method === 'GET') {
        const providedKey = req.headers['x-api-key'] ?? parsed.searchParams.get('apikey');
        if (providedKey !== TORZNAB_API_KEY) {
          res.writeHead(200, { 'Content-Type': 'application/xml; charset=utf-8' });
          res.end(
            '<?xml version="1.0" encoding="UTF-8"?><error code="100" description="Invalid API Key"/>',
          );
          return;
        }
        const action = parsed.searchParams.get('t') ?? '';
        if (action === 'caps') {
          mockState.torznabCapsHits += 1;
          res.writeHead(200, { 'Content-Type': 'application/xml; charset=utf-8' });
          res.end(`<?xml version="1.0" encoding="UTF-8"?>
<caps>
  <server title="Flasharr BitTorrent Swarm Torznab" />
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

        const q = (parsed.searchParams.get('q') ?? '').trim();
        const tmdbId = parsed.searchParams.get('tmdbid') ?? '';
        const tvdbId = parsed.searchParams.get('tvdbid') ?? '';
        const isBareRss = action === 'search' && q.length === 0;

        const itemsXml = [];
        const duneTorrent = torrentsBySlug.get('dune-part-two');
        const sevTorrent = torrentsBySlug.get('severance-s01e01');

        if (action === 'movie' || (!isBareRss && (tmdbId === '693134' || /dune/i.test(q)))) {
          mockState.torznabMovieSearchHits += 1;
          if (duneTorrent) {
            itemsXml.push(`    <item>
      <title>${duneTorrent.fileName}</title>
      <guid>dune-part-two-2024-2160p-hevc-torrent</guid>
      <link>${duneTorrent.torrentUrl}</link>
      <size>${duneTorrent.payload.length}</size>
      <enclosure url="${duneTorrent.torrentUrl}" length="${duneTorrent.payload.length}" type="application/x-bittorrent" />
      <torznab:attr name="infohash" value="${duneTorrent.infoHashHex}" />
      <torznab:attr name="tmdbid" value="693134" />
      <torznab:attr name="imdbid" value="tt15239678" />
      <torznab:attr name="seeders" value="64" />
      <torznab:attr name="peers" value="70" />
    </item>`);
          }
        } else if (action === 'tvsearch' || (!isBareRss && (tvdbId === '371980' || /severance/i.test(q)))) {
          mockState.torznabTvSearchHits += 1;
          if (mockState.rssEnabledForSeverance && sevTorrent) {
            itemsXml.push(`    <item>
      <title>${sevTorrent.fileName}</title>
      <guid>severance-s01e01-1080p-hevc-torrent</guid>
      <link>${sevTorrent.torrentUrl}</link>
      <size>${sevTorrent.payload.length}</size>
      <enclosure url="${sevTorrent.torrentUrl}" length="${sevTorrent.payload.length}" type="application/x-bittorrent" />
      <torznab:attr name="infohash" value="${sevTorrent.infoHashHex}" />
      <torznab:attr name="tvdbid" value="371980" />
      <torznab:attr name="seeders" value="48" />
      <torznab:attr name="peers" value="52" />
    </item>`);
          }
        } else if (isBareRss) {
          mockState.torznabRssHits += 1;
          if (mockState.rssEnabledForSeverance && sevTorrent) {
            itemsXml.push(`    <item>
      <title>${sevTorrent.fileName}</title>
      <guid>severance-s01e01-1080p-hevc-torrent</guid>
      <link>${sevTorrent.torrentUrl}</link>
      <size>${sevTorrent.payload.length}</size>
      <enclosure url="${sevTorrent.torrentUrl}" length="${sevTorrent.payload.length}" type="application/x-bittorrent" />
      <torznab:attr name="infohash" value="${sevTorrent.infoHashHex}" />
      <torznab:attr name="tvdbid" value="371980" />
      <torznab:attr name="seeders" value="48" />
      <torznab:attr name="peers" value="52" />
    </item>`);
          }
        }

        res.writeHead(200, { 'Content-Type': 'application/rss+xml; charset=utf-8' });
        res.end(`<?xml version="1.0" encoding="UTF-8"?>
<rss version="2.0" xmlns:torznab="http://torznab.com/schemas/2015/feed">
  <channel>
    <title>Flasharr Swarm Torznab Feed</title>
${itemsXml.join('\n')}
  </channel>
</rss>`);
        return;
      }

      // ---- 4) Subdl Vietnamese `.zip` `.srt` Provider ----------------------
      if (pathname === '/api/v1/subtitles' && req.method === 'GET') {
        if (parsed.searchParams.get('api_key') !== SUBDL_API_KEY) {
          sendJson(res, 401, { status: false, error: 'Invalid Subdl API key' });
          return;
        }
        const langs = parsed.searchParams.get('languages') ?? '';
        const filmName = parsed.searchParams.get('film_name') ?? 'Media';
        mockState.subdlSearches.push({ langs, filmName });
        sendJson(res, 200, {
          status: true,
          subtitles: [
            {
              release_name: `${filmName}.2160p.WEB-DL.HEVC.srt`,
              lang: 'vietnamese',
              language: 'VI',
              url: '/subtitle/swarm-vi.zip',
              hi: false,
              download_count: 3200,
            },
            {
              release_name: `${filmName}.2160p.WEB-DL.HEVC.srt`,
              lang: 'english',
              language: 'EN',
              url: '/subtitle/swarm-en.zip',
              hi: false,
              download_count: 4100,
            },
          ],
        });
        return;
      }
      if (pathname === '/subtitle/swarm-vi.zip' && req.method === 'GET') {
        mockState.viZipDownloads += 1;
        res.writeHead(200, {
          'Content-Type': 'application/zip',
          'Content-Length': String(viZipBytes.length),
        });
        res.end(viZipBytes);
        return;
      }
      if (pathname === '/subtitle/swarm-en.zip' && req.method === 'GET') {
        mockState.enZipDownloads += 1;
        res.writeHead(200, {
          'Content-Type': 'application/zip',
          'Content-Length': String(enZipBytes.length),
        });
        res.end(enZipBytes);
        return;
      }

      // ---- 5) Jellyfin Media Server Notification Receiver ------------------
      if (pathname === '/System/Info' && req.method === 'GET') {
        if (req.headers.authorization !== `MediaBrowser Token="${JELLYFIN_TOKEN}"`) {
          sendJson(res, 401, { message: 'Invalid media server token' });
          return;
        }
        mockState.jellyfinInfoHits += 1;
        sendJson(res, 200, {
          ServerName: 'Flasharr Swarm Jellyfin',
          Version: '10.10.3',
          ProductName: 'Jellyfin Server',
          Id: 'jf-bt-swarm-node',
        });
        return;
      }
      if (pathname === '/Library/Media/Updated' && req.method === 'POST') {
        if (req.headers.authorization !== `MediaBrowser Token="${JELLYFIN_TOKEN}"`) {
          sendJson(res, 401, { message: 'Invalid media server token' });
          return;
        }
        const raw = await readBody(req);
        const body = raw ? JSON.parse(raw) : {};
        const updates = body.Updates ?? body.updates ?? [];
        mockState.jellyfinUpdates.push(...updates);
        res.writeHead(204);
        res.end();
        return;
      }

      sendJson(res, 404, { error: `No swarm mock route for ${req.method} ${pathname}` });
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
  const baseUrl = `http://127.0.0.1:${port}`;
  const announceUrl = `${baseUrl}/announce`;

  return {
    port,
    baseUrl,
    announceUrl,
    torrentsByHash,
    torrentsBySlug,
    mockState,
    registerTorrent: (opts) => {
      const built = buildMultiPieceTorrent({ ...opts, announceUrl });
      torrentsByHash.set(built.infoHashHex, built);
      torrentsBySlug.set(built.slug, built);
      return built;
    },
    close: () => new Promise((resolve) => server.close(() => resolve())),
  };
}

// ============================================================================
// 4. Offline TMDB SQLite Metadata Cache Seeder (Zero External Internet Calls)
// ============================================================================

function seedOfflineTmdbMetadataCache(dbPath) {
  const expiresAt = Date.now() + 7 * 24 * 3600 * 1000;
  const entries = [
    // Health probe fixture (`TmdbHealth` probes `movie_details(550)`)
    {
      key: 'TMDB:/movie/550?append_to_response=alternative_titles,translations,external_ids,keywords,release_dates,watch/providers',
      value: {
        id: 550,
        title: 'Fight Club',
        release_date: '1999-10-15',
        status: 'Released',
        external_ids: { imdb_id: 'tt0137523' },
      },
    },
    // Scenario 3: `Dune: Part Two` (`2024`, `tmdb_id: 693134`, `imdb_id: tt15239678`)
    // `runtime: null` allows synthetic 640 KiB multi-piece MKV payloads to pass MiB/min fake guard.
    {
      key: 'TMDB:/movie/693134?append_to_response=alternative_titles,translations,external_ids,keywords,release_dates,watch/providers',
      value: {
        id: 693134,
        title: 'Dune: Part Two',
        original_title: 'Dune: Part Two',
        release_date: '2024-02-27',
        status: 'Released',
        runtime: null,
        overview: 'Paul Atreides unites with Chani and the Fremen.',
        external_ids: { imdb_id: 'tt15239678' },
      },
    },
    // Scenario 4: `Severance` (`tvdb_id: 371980` -> `tmdb_id: 95396`, Season 1 Episode 1)
    {
      key: 'TMDB:/find/371980?external_source=tvdb_id',
      value: {
        movie_results: [],
        tv_results: [
          {
            id: 95396,
            name: 'Severance',
            original_name: 'Severance',
            first_air_date: '2022-02-18',
          },
        ],
        tv_episode_results: [],
      },
    },
    {
      key: 'TMDB:/tv/95396?append_to_response=alternative_titles,translations,external_ids,keywords,content_ratings,watch/providers',
      value: {
        id: 95396,
        name: 'Severance',
        original_name: 'Severance',
        first_air_date: '2022-02-18',
        number_of_seasons: 1,
        number_of_episodes: 1,
        episode_run_time: [],
        seasons: [
          {
            season_number: 1,
            episode_count: 1,
            name: 'Season 1',
            air_date: '2022-02-18',
          },
        ],
        external_ids: {
          imdb_id: 'tt11280740',
          tvdb_id: 371980,
        },
      },
    },
    {
      key: 'TMDB:/tv/95396/season/1?',
      value: {
        id: 135726,
        name: 'Season 1',
        season_number: 1,
        episodes: [
          {
            id: 1982936,
            name: 'Good News About Hell',
            air_date: '2022-02-18',
            episode_number: 1,
            season_number: 1,
          },
        ],
      },
    },
  ];

  const sql = ['PRAGMA busy_timeout = 5000;', 'BEGIN IMMEDIATE;'];
  for (const entry of entries) {
    const k = entry.key.replace(/'/g, "''");
    const v = JSON.stringify(entry.value).replace(/'/g, "''");
    sql.push(
      `INSERT OR REPLACE INTO metadata_cache (key, value_json, expires_at) VALUES ('${k}', '${v}', ${expiresAt});`,
    );
  }
  sql.push('COMMIT;');
  execFileSync('sqlite3', [dbPath, sql.join('\n')], { stdio: 'pipe' });
}

// ============================================================================
// 5. Binary Polling, Process Helpers, HTTP Client & WebSocket Session Helpers
// ============================================================================

async function waitForFlasharrBinary(maxWaitMs = 180_000) {
  const candidates = [];
  if (process.env.FLASHARR_BIN && process.env.FLASHARR_BIN.trim()) {
    candidates.push(path.resolve(process.env.FLASHARR_BIN.trim()));
  } else {
    candidates.push(
      '/home/queen/agent-workspace/flasharr/backend/target/debug/flasharr',
      path.join(REPO_ROOT, 'backend', 'target', 'debug', 'flasharr'),
      path.join(REPO_ROOT, 'backend', 'target', 'release', 'flasharr'),
    );
  }

  const deadline = Date.now() + maxWaitMs;
  while (Date.now() < deadline) {
    for (const candidate of candidates) {
      try {
        accessSync(candidate, fsConstants.X_OK);
        const st = statSync(candidate);
        if (st.isFile() && st.size > 0) {
          return candidate;
        }
      } catch {
        // Still compiling or not present
      }
    }
    await sleep(500);
  }
  throw new Error(
    `Timed out after ${maxWaitMs}ms waiting for executable flasharr binary at: ${candidates.join(', ')}`,
  );
}

function resolveStaticDir(tempRoot) {
  if (process.env.FLASHARR_STATIC_DIR && process.env.FLASHARR_STATIC_DIR.trim()) {
    const envStatic = path.resolve(process.env.FLASHARR_STATIC_DIR.trim());
    if (existsSync(path.join(envStatic, 'index.html'))) {
      return envStatic;
    }
  }
  const sharedFrontend = '/home/queen/agent-workspace/flasharr/frontend/build';
  if (existsSync(path.join(sharedFrontend, 'index.html'))) {
    return sharedFrontend;
  }
  const localFrontend = path.join(REPO_ROOT, 'frontend', 'build');
  if (existsSync(path.join(localFrontend, 'index.html'))) {
    return localFrontend;
  }
  const fallback = path.join(tempRoot, 'static');
  mkdirSync(fallback, { recursive: true });
  writeFileSync(
    path.join(fallback, 'index.html'),
    '<!doctype html><html><head><meta charset="utf-8"><title>Flasharr</title></head><body><div id="app">Flasharr</div></body></html>',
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
    return { status: res.status, headers: res.headers, contentType, rawText, json };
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
      reject(new Error(`WebSocket error: ${ev.message ?? 'unknown'}`));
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

  const waitForFrame = (predicate, label, timeoutMs = 25000) => {
    const existing = frames.find(predicate);
    if (existing) return Promise.resolve(existing);
    return new Promise((resolve, reject) => {
      const timer = setTimeout(() => {
        reject(
          new Error(
            `Timed out waiting for WS frame (${label}) after ${timeoutMs}ms. Recent frames: ${JSON.stringify(frames.slice(-8))}`,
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
        `flasharr exited early (code=${childState.code}, signal=${childState.signal}):\n${childState.logs.join('')}`,
      );
    }
    try {
      const res = await fetch(`${baseUrl}/api/health`, {
        signal: AbortSignal.timeout(1500),
      });
      if (res.status === 200) return;
    } catch {
      // Waiting for bind
    }
    await sleep(100);
  }
  throw new Error(`Timed out waiting for ${baseUrl}/api/health:\n${childState.logs.join('')}`);
}

// ============================================================================
// 6. Main 5-Scenario Live BitTorrent Swarm & Autonomous *arr Runner
// ============================================================================

async function main() {
  verifyBencodeSelfTest();

  const suiteStarted = performance.now();
  const flasharrBin = await waitForFlasharrBinary();
  const tempRoot = mkdtempSync(path.join(os.tmpdir(), 'flasharr-v3-bt-swarm-'));
  const dataDir = path.join(tempRoot, 'data');
  const downloadsDir = path.join(tempRoot, 'downloads');
  const moviesDir = path.join(tempRoot, 'movies');
  const tvDir = path.join(tempRoot, 'tv');
  for (const dir of [dataDir, downloadsDir, moviesDir, tvDir]) {
    mkdirSync(dir, { recursive: true });
  }
  const staticDir = resolveStaticDir(tempRoot);

  // Start two local TCP BitTorrent Wire Protocol seeder listeners (`127.0.0.1:0`)
  // and the local HTTP Tracker + Torznab + Subdl + Jellyfin service.
  let seederA = null;
  let seederB = null;
  let swarmHttp = null;
  let serverProc = null;
  const childState = { exited: false, code: null, signal: null, logs: [] };

  const scenarioMetrics = {};
  const backendDiagnostics = [];

  try {
    const sharedSeederPorts = [0, 0];
    swarmHttp = await startSwarmHttpAndMockServices({ seederPorts: sharedSeederPorts });
    seederA = await startBtTcpSeederPeer(swarmHttp.torrentsByHash, '-FA3000-SWARMSEED001');
    seederB = await startBtTcpSeederPeer(swarmHttp.torrentsByHash, '-FA3000-SWARMSEED002');
    sharedSeederPorts[0] = seederA.port;
    sharedSeederPorts[1] = seederB.port;

    // Pre-build deterministic multi-piece MKV torrents for all 5 scenarios:
    // Scenario 1: 768 KiB (24 x 32 KiB pieces = 48 BEP-3 blocks) 2160p HEVC MKV via bare magnet:
    // 14 ms/block (~672 ms transfer) spans >= 1 WebSocket 500ms progress tick + 250ms BT sampler!
    const bladeRunnerTorrent = swarmHttp.registerTorrent({
      slug: 'blade-runner-1982',
      fileName: 'Blade.Runner.1982.2160p.UHD.BluRay.x265.mkv',
      payload: buildSyntheticMkv({
        width: 3840,
        height: 2160,
        hdr10: true,
        exactTotalBytes: 768 * 1024,
        seed: 0x11,
      }),
      pieceLength: PIECE_LENGTH_32K,
      blockDelayMs: 14,
    });

    // Scenario 2A: 768 KiB (24 pieces = 48 blocks) throttled magnet (~40ms/block) for 409 + pause + resume
    const throttledPauseTorrent = swarmHttp.registerTorrent({
      slug: 'interstellar-throttled',
      fileName: 'Interstellar.2014.2160p.UHD.BluRay.HEVC.mkv',
      payload: buildSyntheticMkv({
        width: 3840,
        height: 2160,
        hdr10: true,
        exactTotalBytes: 768 * 1024,
        seed: 0x22,
      }),
      pieceLength: PIECE_LENGTH_32K,
      blockDelayMs: 40,
    });

    // Scenario 2B: 768 KiB throttled magnet (~50ms/block) for cancel + DELETE lifecycle
    const throttledCancelTorrent = swarmHttp.registerTorrent({
      slug: 'tenet-cancel',
      fileName: 'Tenet.2020.2160p.UHD.BluRay.HEVC.mkv',
      payload: buildSyntheticMkv({
        width: 3840,
        height: 2160,
        hdr10: true,
        exactTotalBytes: 768 * 1024,
        seed: 0x33,
      }),
      pieceLength: PIECE_LENGTH_32K,
      blockDelayMs: 50,
    });

    // Scenario 3: 640 KiB (20 pieces = 40 blocks) 3840x2160 HEVC HDR10 MKV (no embedded VI sub!)
    const duneTorrent = swarmHttp.registerTorrent({
      slug: 'dune-part-two',
      fileName: 'Dune.Part.Two.2024.2160p.WEB-DL.HEVC.mkv',
      payload: buildSyntheticMkv({
        width: 3840,
        height: 2160,
        hdr10: true,
        subLangs: ['eng'],
        exactTotalBytes: 640 * 1024,
        seed: 0x44,
      }),
      pieceLength: PIECE_LENGTH_32K,
    });

    // Scenario 4: 512 KiB (16 pieces = 32 blocks) 1920x1080 HEVC MKV for Sonarr RssSync
    const severanceTorrent = swarmHttp.registerTorrent({
      slug: 'severance-s01e01',
      fileName: 'Severance.S01E01.1080p.WEB-DL.HEVC.mkv',
      payload: buildSyntheticMkv({
        width: 1920,
        height: 1080,
        hdr10: false,
        subLangs: ['eng'],
        exactTotalBytes: 512 * 1024,
        seed: 0x55,
      }),
      pieceLength: PIECE_LENGTH_32K,
    });

    // Scenario 5: 512 KiB (16 pieces = 32 blocks) 3840x2160 HEVC MKV with piece #0 SHA-1 corruption
    const corruptRecoveryTorrent = swarmHttp.registerTorrent({
      slug: 'oppenheimer-corrupt-piece0',
      fileName: 'Oppenheimer.2023.2160p.WEB-DL.HEVC.mkv',
      payload: buildSyntheticMkv({
        width: 3840,
        height: 2160,
        hdr10: true,
        exactTotalBytes: 512 * 1024,
        seed: 0x66,
      }),
      pieceLength: PIECE_LENGTH_32K,
      injectCorruptPiece0Once: true,
    });

    // Spawn real compiled `flasharr` server process
    const port = await findFreePort();
    const baseUrl = `http://127.0.0.1:${port}`;
    const wsUrl = `ws://127.0.0.1:${port}/api/ws`;
    const bootT0 = performance.now();

    serverProc = spawn(flasharrBin, [], {
      cwd: REPO_ROOT,
      env: {
        ...process.env,
        FLASHARR_PORT: String(port),
        FLASHARR_APPDATA_DIR: dataDir,
        FLASHARR_STATIC_DIR: staticDir,
        FLASHARR_COOKIE_SECURE: 'false',
        RUST_LOG: process.env.RUST_LOG ?? 'info,librqbit=warn',
      },
      stdio: ['ignore', 'pipe', 'pipe'],
    });

    const pushLog = (chunk) => {
      childState.logs.push(chunk.toString('utf8'));
      if (childState.logs.length > 400) childState.logs.shift();
    };
    serverProc.stdout.on('data', pushLog);
    serverProc.stderr.on('data', pushLog);
    serverProc.on('exit', (code, signal) => {
      childState.exited = true;
      childState.code = code;
      childState.signal = signal;
    });

    await waitForServerReady(baseUrl, childState);
    const coldBootMs = Number((performance.now() - bootT0).toFixed(1));
    console.log(`[setup] Binary: ${flasharrBin}`);
    console.log(
      `[setup] Flasharr ready at ${baseUrl} in ${coldBootMs} ms (tracker=${swarmHttp.announceUrl}, seeders=127.0.0.1:${seederA.port},${seederB.port})`,
    );

    const api = createApiClient(baseUrl);

    // Bootstrap first-run admin session + ephemeral `/downloads`, `/movies`, `/tv` paths
    // on the same temp filesystem (`link_kind: 'hardlink'`). ZERO plugins or accounts added yet!
    const setupRes = await api.request('POST', '/api/setup', {
      body: { username: ADMIN_USER, password: ADMIN_PASS },
      captureCookie: true,
    });
    assert.equal(setupRes.status, 200, `POST /api/setup failed: ${setupRes.rawText}`);

    const dlCfg = await api.authed('PUT', '/api/settings/downloads', {
      body: {
        download_root: downloadsDir,
        max_concurrent: 4,
        speed_limit_kib: null,
        segments_per_file: 4,
        max_reassign_kib: 512,
        auto_speed_up: false,
      },
    });
    assert.equal(dlCfg.status, 200, `PUT /api/settings/downloads failed: ${dlCfg.rawText}`);

    const libCfg = await api.authed('PUT', '/api/settings/library', {
      body: {
        movies_root: moviesDir,
        series_root: tvDir,
        link_kind: 'hardlink',
        symlink_real_base: null,
      },
    });
    assert.equal(libCfg.status, 200, `PUT /api/settings/library failed: ${libCfg.rawText}`);
    await sleep(100);

    const runScenario = async (num, title, fn) => {
      const t0 = performance.now();
      try {
        const detail = await fn();
        const ms = Number((performance.now() - t0).toFixed(1));
        console.log(`PASS [${num}/5] ${title} (${ms} ms) — ${detail}`);
      } catch (err) {
        const ms = Number((performance.now() - t0).toFixed(1));
        console.error(`FAIL [${num}/5] ${title} (${ms} ms):\n${err?.stack ?? err}`);
        console.error(`--- Recent flasharr server logs ---\n${childState.logs.slice(-40).join('')}`);
        throw err;
      }
    };

    // ========================================================================
    // Scenario 1: Zero-Config Direct `magnet:` URI Swarm Transfer
    //             (`BEP-9 ut_metadata` + Multi-Piece `BEP-3` + `/api/ws` Progress)
    // ========================================================================
    await runScenario(
      1,
      'Zero-Config Direct magnet: Swarm Transfer (BEP-9 ut_metadata + 24-Piece BEP-3 + /api/ws + SHA-256)',
      async () => {
        // Confirm ZERO plugin instances exist before Scenario 1!
        const instancesBefore = await api.authed('GET', '/api/plugin-instances');
        assert.equal(instancesBefore.status, 200);
        assert.equal(
          instancesBefore.json?.length ?? 0,
          0,
          'Scenario 1 must run with zero configured accounts or plugin instances',
        );

        const ws = await openWsSession(wsUrl, api.getCookie());
        try {
          ws.send({ type: 'subscribe', topic: 'acquisition' });
          await ws.waitForFrame(
            (f) => f.type === 'subscribed' && f.topic === 'acquisition',
            'subscribed:acquisition:s1',
          );

          const transferT0 = performance.now();
          const createRes = await api.authed('POST', '/api/acquisitions', {
            body: { url: bladeRunnerTorrent.magnetUri },
          });
          assert.equal(
            createRes.status,
            201,
            `Expected 201 Created for zero-config magnet, got ${createRes.status}: ${createRes.rawText}`,
          );
          const acqId = createRes.json?.id;
          assert.ok(acqId, 'Expected acquisition id');

          await ws.waitForFrame(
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
            25000,
          );
          const transferMs = Number((performance.now() - transferT0).toFixed(1));

          const detail = await api.authed('GET', `/api/acquisitions/${acqId}`);
          assert.equal(detail.status, 200);
          assert.equal(
            detail.json?.state,
            'completed',
            `Expected magnet acquisition to complete, got: ${detail.rawText}`,
          );

          // Verify WS state transitions observed for this acquisition
          const acqEvents = ws.frames
            .filter((f) => f.type === 'events' && f.topic === 'acquisition')
            .flatMap((f) => f.items.map((it) => it.event))
            .filter((ev) => ev?.id === acqId);
          const statesSeen = [...new Set(acqEvents.map((e) => e.state).filter(Boolean))];
          assert.ok(
            statesSeen.includes('completed'),
            `Expected WS transitions to include completed, saw: ${statesSeen.join(' -> ')}`,
          );

          // Verify BEP-10 + BEP-9 `ut_metadata` exchange and all 24 BEP-3 pieces on TCP seeder!
          assert.ok(
            bladeRunnerTorrent.stats.trackerAnnounces >= 1,
            'Expected HTTP /announce hit from librqbit',
          );
          assert.ok(
            bladeRunnerTorrent.stats.bep10Handshakes >= 1,
            'Expected BEP-10 extended handshake bit from librqbit',
          );
          assert.ok(
            bladeRunnerTorrent.stats.utMetadataRequests >= 1 &&
              bladeRunnerTorrent.stats.utMetadataResponses >= 1,
            `Expected BEP-9 ut_metadata exchange >= 1, got req=${bladeRunnerTorrent.stats.utMetadataRequests} res=${bladeRunnerTorrent.stats.utMetadataResponses}`,
          );
          assert.equal(
            bladeRunnerTorrent.stats.torrentFileFetches,
            0,
            'Pure magnet: resolution must use BEP-9 ut_metadata (0 .torrent HTTP fetches)',
          );
          assert.equal(
            bladeRunnerTorrent.stats.uniquePiecesServed.size,
            bladeRunnerTorrent.numPieces,
            `Expected all ${bladeRunnerTorrent.numPieces} pieces served over BEP-3`,
          );

          // Assert 100% byte-exact SHA-256 of the downloaded 768 KiB 24-piece MKV on disk!
          const diskMatches = findFilesRecursive(downloadsDir).filter((p) =>
            p.endsWith(bladeRunnerTorrent.fileName),
          );
          assert.equal(
            diskMatches.length,
            1,
            `Expected downloaded ${bladeRunnerTorrent.fileName} on disk, found: ${JSON.stringify(diskMatches)}`,
          );
          const diskBuf = readFileSync(diskMatches[0]);
          assert.equal(diskBuf.length, bladeRunnerTorrent.payload.length);
          const actualSha256 = sha256Hex(diskBuf);
          assert.equal(
            actualSha256,
            bladeRunnerTorrent.expectedSha256,
            'Downloaded multi-piece magnet MKV SHA-256 mismatch!',
          );

          const throughputMibPerSec = Number(
            (bladeRunnerTorrent.payload.length / (1024 * 1024) / (transferMs / 1000)).toFixed(2),
          );
          scenarioMetrics.scenario1_zero_config_magnet = {
            file: bladeRunnerTorrent.fileName,
            bytes: bladeRunnerTorrent.payload.length,
            pieces: bladeRunnerTorrent.numPieces,
            blocks_served: bladeRunnerTorrent.stats.blockRequests,
            bep9_ut_metadata_exchanges: bladeRunnerTorrent.stats.utMetadataResponses,
            transfer_ms: transferMs,
            throughput_mib_s: throughputMibPerSec,
            ws_states: statesSeen,
            sha256: actualSha256,
          };

          return `${bladeRunnerTorrent.numPieces} pieces (${bladeRunnerTorrent.stats.blockRequests} blocks, ${throughputMibPerSec} MiB/s), BEP-9 ut_metadata=${bladeRunnerTorrent.stats.utMetadataResponses}, WS=[${statesSeen.join('->')}], SHA-256=${actualSha256.slice(0, 16)}…`;
        } finally {
          ws.close();
        }
      },
    );

    // ========================================================================
    // Scenario 2: Info-Hash Deduplication (`409 Conflict`) & Throttled Torrent
    //             Pause / Resume / Cancel / Delete Lifecycle
    // ========================================================================
    await runScenario(
      2,
      'Info-Hash Deduplication (409 Conflict) & Throttled Magnet Pause / Resume / Cancel / Delete',
      async () => {
        const ws = await openWsSession(wsUrl, api.getCookie());
        try {
          ws.send({ type: 'subscribe', topic: 'acquisition' });
          await ws.waitForFrame(
            (f) => f.type === 'subscribed' && f.topic === 'acquisition',
            'subscribed:acquisition:s2',
          );

          // 1) Start throttled 24-piece magnet (~40ms per 16 KiB block => ~1.9s total)
          const start1 = await api.authed('POST', '/api/acquisitions', {
            body: { url: throttledPauseTorrent.magnetUri },
          });
          assert.equal(start1.status, 201, `Start throttled magnet: ${start1.rawText}`);
          const acq1Id = start1.json.id;

          // Wait until blocks are actively transferring in `downloading` state
          let deliveredAtPause = 0;
          for (let i = 0; i < 50; i += 1) {
            const cur = await api.authed('GET', `/api/acquisitions/${acq1Id}`);
            if (
              cur.json?.state === 'downloading' &&
              throttledPauseTorrent.stats.blocksDelivered >= 3
            ) {
              deliveredAtPause = throttledPauseTorrent.stats.blocksDelivered;
              break;
            }
            await sleep(50);
          }
          assert.ok(
            deliveredAtPause >= 3 && deliveredAtPause < 48,
            `Expected throttled torrent to be mid-flight (3..47 blocks delivered), got ${throttledPauseTorrent.stats.blocksDelivered}`,
          );

          // 2) Re-submit exact same magnet AND uppercase/variant-dn magnet with identical info_hash
          //    while active -> must return `409 Conflict` with `existing_id === acq1Id`!
          const dupExact = await api.authed('POST', '/api/acquisitions', {
            body: { url: throttledPauseTorrent.magnetUri },
          });
          assert.equal(dupExact.status, 409, `Expected 409 Conflict on duplicate magnet: ${dupExact.rawText}`);
          assert.equal(dupExact.json?.error?.code, 'conflict');
          assert.equal(dupExact.json?.error?.details?.existing_id, acq1Id);

          const variantMagnet = `magnet:?xt=urn:btih:${throttledPauseTorrent.infoHashHex.toUpperCase()}&dn=Variant.Name.mkv`;
          const dupVariant = await api.authed('POST', '/api/acquisitions', {
            body: { url: variantMagnet },
          });
          assert.equal(
            dupVariant.status,
            409,
            `Expected 409 Conflict on case-insensitive info-hash dedupe: ${dupVariant.rawText}`,
          );
          assert.equal(dupVariant.json?.error?.details?.existing_id, acq1Id);

          // 3) `POST /api/acquisitions/{id}/pause` -> `paused`
          const pauseRes = await api.authed('POST', `/api/acquisitions/${acq1Id}/pause`);
          assert.equal(pauseRes.status, 200, `Pause failed: ${pauseRes.rawText}`);
          assert.equal(pauseRes.json?.state, 'paused');

          const deliveredRightAfterPause = throttledPauseTorrent.stats.blocksDelivered;
          await sleep(250);
          const deliveredDuringPause =
            throttledPauseTorrent.stats.blocksDelivered - deliveredRightAfterPause;
          if (deliveredDuringPause > 1) {
            backendDiagnostics.push({
              kind: 'pause_does_not_pause_librqbit_session',
              detail: `While acquisition ${acq1Id} was in state="paused", librqbit continued receiving ${deliveredDuringPause} 16 KiB piece blocks over 250ms because Engine::pause cancels run_job without calling librqbit Session::pause.`,
            });
          }

          // 4) Unthrottle remaining blocks & `POST /api/acquisitions/{id}/resume` -> completes 100% SHA-256!
          throttledPauseTorrent.blockDelayMs = 5;
          const resumeRes = await api.authed('POST', `/api/acquisitions/${acq1Id}/resume`);
          assert.equal(resumeRes.status, 200, `Resume failed: ${resumeRes.rawText}`);
          assert.ok(
            ['queued', 'resolving', 'downloading', 'placing', 'completed'].includes(
              resumeRes.json?.state,
            ),
          );

          await ws.waitForFrame(
            (f) =>
              f.type === 'events' &&
              f.topic === 'acquisition' &&
              f.items.some(
                (it) =>
                  it.event?.kind === 'acquisition_changed' &&
                  it.event?.id === acq1Id &&
                  it.event?.state === 'completed',
              ),
            `acquisition:${acq1Id}:completed-after-resume`,
            25000,
          );

          const resumedFiles = findFilesRecursive(downloadsDir).filter((p) =>
            p.endsWith(throttledPauseTorrent.fileName),
          );
          assert.equal(resumedFiles.length, 1);
          const resumedSha256 = sha256Hex(readFileSync(resumedFiles[0]));
          assert.equal(
            resumedSha256,
            throttledPauseTorrent.expectedSha256,
            'Resumed multi-piece torrent SHA-256 mismatch!',
          );

          // 5) Start a third torrent (`throttledCancelTorrent`), wait until active, then
          //    `POST /api/acquisitions/{id2}/cancel` + `DELETE /api/acquisitions/{id2}`!
          const start2 = await api.authed('POST', '/api/acquisitions', {
            body: { url: throttledCancelTorrent.magnetUri },
          });
          assert.equal(start2.status, 201, `Start cancel-test magnet: ${start2.rawText}`);
          const acq2Id = start2.json.id;

          for (let i = 0; i < 50; i += 1) {
            const cur = await api.authed('GET', `/api/acquisitions/${acq2Id}`);
            if (
              cur.json?.state === 'downloading' &&
              throttledCancelTorrent.stats.blocksDelivered >= 2
            ) {
              break;
            }
            await sleep(50);
          }

          const cancelRes = await api.authed('POST', `/api/acquisitions/${acq2Id}/cancel`);
          assert.equal(cancelRes.status, 200, `Cancel failed: ${cancelRes.rawText}`);
          assert.equal(cancelRes.json?.state, 'cancelled');

          const deliveredAtCancel = throttledCancelTorrent.stats.blocksDelivered;
          const delRes = await api.authed('DELETE', `/api/acquisitions/${acq2Id}`);
          assert.equal(delRes.status, 204, `DELETE failed: ${delRes.rawText}`);

          await ws.waitForFrame(
            (f) =>
              f.type === 'events' &&
              f.topic === 'acquisition' &&
              f.items.some(
                (it) => it.event?.kind === 'acquisition_removed' && it.event?.id === acq2Id,
              ),
            `acquisition_removed:${acq2Id}`,
          );

          const getDeleted = await api.authed('GET', `/api/acquisitions/${acq2Id}`);
          assert.equal(getDeleted.status, 404, 'Deleted torrent acquisition must return 404');

          await sleep(250);
          const deliveredAfterCancel =
            throttledCancelTorrent.stats.blocksDelivered - deliveredAtCancel;
          const leftoverCancelFiles = findFilesRecursive(path.join(downloadsDir, acq2Id));
          if (deliveredAfterCancel > 1 || leftoverCancelFiles.length > 0) {
            backendDiagnostics.push({
              kind: 'cancel_does_not_delete_librqbit_managed_torrent_or_staging_files',
              detail: `After cancelling & deleting ${acq2Id}, librqbit continued receiving ${deliveredAfterCancel} 16 KiB piece blocks and left ${leftoverCancelFiles.length} file(s) in staging folder because Engine::remove does not invoke librqbit Session::delete(..., true) and remove_files only iterates job.files (empty for torrents).`,
            });
          }
          // Stop feeding blocks to the cancelled torrent so background traffic stays quiet
          throttledCancelTorrent.blockDelayMs = 0;

          scenarioMetrics.scenario2_dedupe_and_lifecycle = {
            conflict_status: dupExact.status,
            variant_hash_conflict_status: dupVariant.status,
            existing_id_matched: dupExact.json.error.details.existing_id === acq1Id,
            paused_at_blocks_delivered: deliveredAtPause,
            resumed_sha256: resumedSha256,
            cancelled_and_deleted_404: getDeleted.status === 404,
            background_blocks_delivered_during_250ms_pause: deliveredDuringPause,
            background_blocks_delivered_after_cancel: deliveredAfterCancel,
            leftover_staging_files_after_cancel: leftoverCancelFiles.length,
          };

          return `409 Conflict (exact + uppercase hash -> existing_id=${acq1Id}), pause->resume SHA-256=${resumedSha256.slice(0, 16)}…, cancel+DELETE->204/404 verified`;
        } finally {
          ws.close();
        }
      },
    );

    // ========================================================================
    // Scenario 3: Autonomous Embedded Radarr `MissingMoviesSearch` -> Torznab
    //             `.torrent` Grab -> BitTorrent Swarm Transfer -> Hardlink
    //             Auto-Import -> `MediaProbe` -> Bazarr `VI` `.srt` -> Jellyfin
    // ========================================================================
    await runScenario(
      3,
      'Autonomous Embedded Radarr MissingMoviesSearch -> Torznab .torrent -> Swarm -> Hardlink -> MediaProbe -> VI .srt -> Jellyfin',
      async () => {
        // 1) Seed offline TMDB metadata cache in SQLite & register TMDB, Torznab, Subdl, Jellyfin plugins!
        seedOfflineTmdbMetadataCache(path.join(dataDir, 'flasharr.db'));

        const tmdbInst = await api.authed('POST', '/api/plugin-instances', {
          body: {
            plugin: 'tmdb',
            name: 'Offline Cached TMDB',
            enabled: true,
            settings: {},
            secrets: { api_key: TMDB_OFFLINE_KEY },
          },
        });
        assert.equal(tmdbInst.status, 201, `Create tmdb instance: ${tmdbInst.rawText}`);

        const torznabInst = await api.authed('POST', '/api/plugin-instances', {
          body: {
            plugin: 'torznab',
            name: 'Local Swarm Torznab',
            enabled: true,
            settings: {
              url: `${swarmHttp.baseUrl}/torznab/api`,
              format: 'torznab',
              min_gap_ms: 0,
            },
            secrets: { api_key: TORZNAB_API_KEY },
          },
        });
        assert.equal(torznabInst.status, 201, `Create torznab instance: ${torznabInst.rawText}`);
        const tzHealth = await api.authed(
          'POST',
          `/api/plugin-instances/${torznabInst.json.id}/test`,
        );
        assert.equal(tzHealth.json?.healthy, true, `Torznab test failed: ${tzHealth.rawText}`);

        const subdlInst = await api.authed('POST', '/api/plugin-instances', {
          body: {
            plugin: 'subdl',
            name: 'Local Swarm Subdl VI',
            enabled: true,
            settings: {
              url: swarmHttp.baseUrl,
              download_url: swarmHttp.baseUrl,
            },
            secrets: { api_key: SUBDL_API_KEY },
          },
        });
        assert.equal(subdlInst.status, 201, `Create subdl instance: ${subdlInst.rawText}`);

        const jfInst = await api.authed('POST', '/api/plugin-instances', {
          body: {
            plugin: 'jellyfin',
            name: 'Local Swarm Jellyfin',
            enabled: true,
            settings: {
              url: swarmHttp.baseUrl,
              path_from: tempRoot,
              path_to: '/jellyfin',
            },
            secrets: { api_key: JELLYFIN_TOKEN },
          },
        });
        assert.equal(jfInst.status, 201, `Create jellyfin instance: ${jfInst.rawText}`);
        const jfHealth = await api.authed('POST', `/api/plugin-instances/${jfInst.json.id}/test`);
        assert.equal(jfHealth.json?.healthy, true, `Jellyfin test failed: ${jfHealth.rawText}`);

        // Resolve Ultra-HD 4K quality profile id so 2160p WEB-DL is allowed!
        const profilesRes = await api.authed('GET', '/api/arr/config/quality-profiles?library=radarr');
        assert.equal(profilesRes.status, 200);
        const uhdProfile = profilesRes.json.find((p) => p.name === 'Ultra-HD 4K');
        assert.ok(uhdProfile, `Expected Ultra-HD 4K profile, got ${profilesRes.rawText}`);

        // 2) Add monitored missing movie `Dune: Part Two` (`2024`, `tmdb_id: 693134`) with `search_on_add: false`
        //    so we first verify it appears in `/api/arr/wanted/missing` (`has_file: false`)!
        const addMovieRes = await api.authed('POST', '/api/library/movies', {
          body: {
            tmdb_id: 693134,
            quality_profile_id: uhdProfile.id,
            monitored: true,
            tags: ['bt-swarm-4k'],
            search_on_add: false,
          },
        });
        assert.equal(addMovieRes.status, 200, `Add Dune: Part Two failed: ${addMovieRes.rawText}`);
        const duneLibraryId = Number(addMovieRes.json?.id);
        assert.ok(duneLibraryId > 0, 'Expected movie library_id');

        const missingBefore = await api.authed('GET', '/api/arr/wanted/missing');
        assert.equal(missingBefore.status, 200);
        assert.ok(
          missingBefore.json?.items?.some(
            (w) => w.library === 'radarr' && w.title === 'Dune: Part Two' && w.has_file === false,
          ),
          `Expected Dune: Part Two in /api/arr/wanted/missing before search, got ${missingBefore.rawText}`,
        );

        // 3) Trigger autonomous `MissingMoviesSearch` (`POST /api/arr/wanted/search` `{ cutoff: false }`)!
        const pipelineT0 = performance.now();
        const searchCmd = await api.authed('POST', '/api/arr/wanted/search', {
          body: { cutoff: false },
        });
        assert.equal(searchCmd.status, 200, `Trigger wanted/search failed: ${searchCmd.rawText}`);

        // 4) Wait for the fully autonomous pipeline to complete:
        //    Torznab search -> `.torrent` fetch -> `librqbit` 20-piece download -> hardlink import
        //    -> `MediaProbe` -> Bazarr-lite `.vi.srt` sidecar -> Jellyfin `/Library/Media/Updated`!
        const expectedMoviePath = path.join(
          moviesDir,
          'Dune_ Part Two (2024)',
          'Dune_ Part Two (2024).mkv',
        );
        const expectedViSrtPath = path.join(
          moviesDir,
          'Dune_ Part Two (2024)',
          'Dune_ Part Two (2024).vi.srt',
        );

        let pipelineDone = false;
        const deadline = Date.now() + 25000;
        while (Date.now() < deadline) {
          const wantedNow = await api.authed('GET', '/api/arr/wanted/missing');
          const stillWanted = wantedNow.json?.items?.some((w) => w.title === 'Dune: Part Two');
          if (
            !stillWanted &&
            existsSync(expectedMoviePath) &&
            existsSync(expectedViSrtPath) &&
            swarmHttp.mockState.jellyfinUpdates.some((u) =>
              String(u.Path ?? u.path ?? '').includes('Dune_ Part Two (2024)'),
            )
          ) {
            pipelineDone = true;
            break;
          }
          await sleep(80);
        }
        const autonomousRadarrMs = Number((performance.now() - pipelineT0).toFixed(1));
        assert.ok(
          pipelineDone,
          `Autonomous Radarr pipeline did not complete in time: movieExists=${existsSync(expectedMoviePath)}, viSrtExists=${existsSync(expectedViSrtPath)}, jfUpdates=${JSON.stringify(swarmHttp.mockState.jellyfinUpdates)}`,
        );

        // Check if GET /api/library/movies serves stale 30s cached list before POST /api/library/sync
        await api.authed('POST', '/api/library/sync');
        const moviesAfterImport = await api.authed('GET', '/api/library/movies');
        const duneEntry = moviesAfterImport.json?.items?.find((m) => m.tmdb_id === 693134);
        assert.equal(
          duneEntry?.has_file,
          true,
          `Expected Dune: Part Two has_file=true in GET /api/library/movies, got ${JSON.stringify(duneEntry)}`,
        );

        // (a) Verify Torznab search & `.torrent` fetch
        assert.ok(swarmHttp.mockState.torznabMovieSearchHits >= 1, 'Expected Torznab movie search');
        assert.equal(duneTorrent.stats.torrentFileFetches, 1, 'Expected exact 1 .torrent fetch');
        assert.equal(
          duneTorrent.stats.uniquePiecesServed.size,
          duneTorrent.numPieces,
          `Expected all ${duneTorrent.numPieces} pieces downloaded via librqbit`,
        );

        // (b) & (c) Verify hardlink placement (`stat.nlink >= 2` + shared inode + 100% SHA-256)!
        const stagingDuneFiles = findFilesRecursive(downloadsDir).filter((p) =>
          p.endsWith(duneTorrent.fileName),
        );
        assert.equal(stagingDuneFiles.length, 1, 'Expected seed file preserved in /downloads');
        const seedStat = statSync(stagingDuneFiles[0]);
        const libraryStat = statSync(expectedMoviePath);
        assert.ok(
          libraryStat.nlink >= 2,
          `Expected hardlinked movie file stat.nlink >= 2, got ${libraryStat.nlink}`,
        );
        assert.equal(
          libraryStat.ino,
          seedStat.ino,
          'Hardlinked movie file in /movies and seed file in /downloads must share identical inode!',
        );
        assert.equal(
          sha256Hex(readFileSync(expectedMoviePath)),
          duneTorrent.expectedSha256,
          'Imported movie MKV SHA-256 mismatch!',
        );

        // (d) Verify `MediaProbe` `3840x2160` `HEVC` `HDR10` metadata on the imported movie file!
        let duneProbe = null;
        let duneSubs = null;
        for (let fid = 1; fid <= 10; fid += 1) {
          const tr = await api.authed('GET', `/api/subtitles/file/${fid}`);
          if (tr.status === 200 && tr.json?.relative_path?.includes('Dune_ Part Two (2024).mkv')) {
            duneProbe = tr.json.probe;
            duneSubs = tr.json.subtitles;
            break;
          }
        }
        assert.ok(duneProbe, 'Expected probed movie file entry via GET /api/subtitles/file/:id');
        assert.equal(duneProbe.container, 'matroska');
        assert.equal(duneProbe.video_tracks?.[0]?.width, 3840);
        assert.equal(duneProbe.video_tracks?.[0]?.height, 2160);
        assert.equal(duneProbe.video_tracks?.[0]?.codec, 'HEVC');
        assert.equal(duneProbe.video_tracks?.[0]?.hdr_hint, 'HDR10');

        // (e) Verify Vietnamese `.srt` sidecar written & registered (and embedded EN skipped!)
        const viSrtText = readFileSync(expectedViSrtPath, 'utf8');
        assert.ok(!viSrtText.startsWith('\uFEFF'), 'BOM must be stripped from .vi.srt');
        assert.ok(viSrtText.includes(VIET_SRT_LINE), 'Vietnamese UTF-8 diacritics must be intact');
        assert.ok(
          duneSubs?.some((s) => s.language === 'vi' && s.format === 'srt' && s.provider === 'subdl'),
          'Expected registered Vietnamese .srt in library_subtitles',
        );
        assert.equal(
          swarmHttp.mockState.enZipDownloads,
          0,
          'Embedded English track in MKV must skip English HTTP subtitle download',
        );

        // (f) Verify Jellyfin `/Library/Media/Updated` webhook with mapped `/jellyfin/movies/...` path
        const jfDuneUpdate = swarmHttp.mockState.jellyfinUpdates.find((u) =>
          String(u.Path ?? u.path ?? '').includes('Dune_ Part Two (2024)'),
        );
        const jfDunePath = jfDuneUpdate?.Path ?? jfDuneUpdate?.path ?? '';
        assert.ok(
          jfDunePath.startsWith('/jellyfin/movies/Dune_ Part Two (2024)'),
          `Expected mapped /jellyfin/movies/... path, got "${jfDunePath}"`,
        );

        // (g) Verify movie transitioned out of `/api/arr/wanted/missing` (`has_file: true`)!
        const missingAfter = await api.authed('GET', '/api/arr/wanted/missing');
        assert.equal(missingAfter.status, 200);
        assert.ok(
          !missingAfter.json?.items?.some((w) => w.title === 'Dune: Part Two'),
          `Dune: Part Two must be removed from /api/arr/wanted/missing after import, got ${missingAfter.rawText}`,
        );

        scenarioMetrics.scenario3_autonomous_radarr = {
          movie: 'Dune: Part Two (2024)',
          tmdb_id: 693134,
          end_to_end_latency_ms: autonomousRadarrMs,
          pieces: duneTorrent.numPieces,
          bytes: duneTorrent.payload.length,
          hardlink_nlink: libraryStat.nlink,
          shared_inode: libraryStat.ino === seedStat.ino,
          media_probe: '3840x2160 HEVC HDR10 (matroska)',
          vietnamese_srt: path.basename(expectedViSrtPath),
          jellyfin_webhook_path: jfDunePath,
        };

        return `e2e=${autonomousRadarrMs} ms, ${duneTorrent.numPieces} pieces, hardlink nlink=${libraryStat.nlink} (ino=${libraryStat.ino}), MediaProbe=3840x2160 HEVC HDR10, VI .srt + Jellyfin("${jfDunePath}") verified`;
      },
    );

    // ========================================================================
    // Scenario 4: Autonomous Embedded Sonarr `RssSync` -> Episode `.torrent`
    //             Swarm Transfer -> `/tv` Auto-Import & `rss_seen` Deduplication
    // ========================================================================
    await runScenario(
      4,
      'Autonomous Embedded Sonarr RssSync -> Episode .torrent Swarm Transfer -> /tv Hardlink Auto-Import & rss_seen Deduplication',
      async () => {
        // 1) Add monitored series `Severance` (`tvdb_id: 371980`, `S01E01`) in Embedded Sonarr
        const stdProfileRes = await api.authed(
          'GET',
          '/api/arr/config/quality-profiles?library=sonarr',
        );
        const stdProfile = stdProfileRes.json.find((p) => p.name === 'Standard 1080p');
        assert.ok(stdProfile, 'Expected Standard 1080p profile');

        const addSeriesRes = await api.authed('POST', '/api/library/series', {
          body: {
            tvdb_id: 371980,
            quality_profile_id: stdProfile.id,
            monitored: true,
            season_folder: true,
            tags: ['bt-swarm-tv'],
            search_on_add: false,
          },
        });
        assert.equal(addSeriesRes.status, 200, `Add Severance failed: ${addSeriesRes.rawText}`);
        const severanceSeriesId = Number(addSeriesRes.json?.id);
        assert.ok(severanceSeriesId > 0, 'Expected Severance library_id');

        const unsyncedSeries = await api.authed('GET', `/api/library/series/${severanceSeriesId}`);
        if (unsyncedSeries.status === 404) {
          backendDiagnostics.push({
            kind: 'library_service_ignores_zero_cache_ttl',
            detail: `GET /api/library/series/${severanceSeriesId} returned 404 immediately after POST /api/library/series because LibraryService::remember discards EmbeddedLibraryManager::cache_ttl() (Duration::ZERO) and enforces a hardcoded 30s cache until POST /api/library/sync.`,
          });
        }
        await api.authed('POST', '/api/library/sync');

        const seriesBefore = await api.authed('GET', `/api/library/series/${severanceSeriesId}`);
        assert.equal(seriesBefore.status, 200);
        const ep1Before = seriesBefore.json?.episodes?.find(
          (e) => e.season === 1 && e.episode === 1,
        );
        assert.ok(ep1Before, `Expected Severance S01E01, got ${seriesBefore.rawText}`);
        assert.equal(ep1Before.has_file, false);

        // 2) Enable `Severance.S01E01.1080p.WEB-DL.HEVC.mkv` `.torrent` in the Torznab RSS feed
        //    and trigger `RssSync` (`POST /api/arr/tasks/run` `{ task_name: "rss_sync" }`)!
        swarmHttp.mockState.rssEnabledForSeverance = true;
        const rssT0 = performance.now();
        const rssRun1 = await api.authed('POST', '/api/arr/tasks/run', {
          body: { task_name: 'rss_sync' },
        });
        assert.equal(rssRun1.status, 200, `First rss_sync failed: ${rssRun1.rawText}`);

        const expectedEpisodePath = path.join(
          tvDir,
          'Severance (2022)',
          'Season 1',
          'Severance (2022) - S01E01.mkv',
        );
        const expectedEpisodeViSrt = path.join(
          tvDir,
          'Severance (2022)',
          'Season 1',
          'Severance (2022) - S01E01.vi.srt',
        );

        let epImported = false;
        const deadline = Date.now() + 25000;
        while (Date.now() < deadline) {
          const det = await api.authed('GET', `/api/library/series/${severanceSeriesId}`);
          const ep1 = det.json?.episodes?.find((e) => e.season === 1 && e.episode === 1);
          if (ep1?.has_file === true && existsSync(expectedEpisodePath)) {
            epImported = true;
            break;
          }
          await sleep(100);
        }
        const autonomousSonarrMs = Number((performance.now() - rssT0).toFixed(1));
        assert.ok(
          epImported,
          `Autonomous Sonarr RssSync did not import Severance S01E01 in time (path=${expectedEpisodePath})`,
        );

        // Verify `.torrent` swarm transfer + `/tv` hardlink inode sharing + 100% SHA-256!
        assert.ok(swarmHttp.mockState.torznabRssHits >= 1, 'Expected Torznab RSS poll hit');
        assert.equal(
          severanceTorrent.stats.torrentFileFetches,
          1,
          'Expected exact 1 .torrent fetch for Severance S01E01',
        );
        assert.equal(
          severanceTorrent.stats.uniquePiecesServed.size,
          severanceTorrent.numPieces,
          `Expected all ${severanceTorrent.numPieces} pieces downloaded`,
        );

        const stagingSevFiles = findFilesRecursive(downloadsDir).filter((p) =>
          p.endsWith(severanceTorrent.fileName),
        );
        assert.equal(stagingSevFiles.length, 1, 'Expected Severance seed file in /downloads');
        const sevSeedStat = statSync(stagingSevFiles[0]);
        const sevTvStat = statSync(expectedEpisodePath);
        assert.ok(
          sevTvStat.nlink >= 2,
          `Expected hardlinked TV episode stat.nlink >= 2, got ${sevTvStat.nlink}`,
        );
        assert.equal(
          sevTvStat.ino,
          sevSeedStat.ino,
          'Hardlinked TV episode in /tv and seed file in /downloads must share identical inode!',
        );
        assert.equal(
          sha256Hex(readFileSync(expectedEpisodePath)),
          severanceTorrent.expectedSha256,
          'Imported Severance S01E01 SHA-256 mismatch!',
        );

        // Wait briefly for post-import VI subtitle & Jellyfin hook on the episode too
        for (let i = 0; i < 25; i += 1) {
          if (existsSync(expectedEpisodeViSrt)) break;
          await sleep(100);
        }

        // 3) Trigger a SECOND `RssSync` -> verify `rss_seen` deduplication performs `0` duplicate grabs!
        const acqsBeforeSecondRss = await api.authed('GET', '/api/acquisitions');
        const acqCountBefore = acqsBeforeSecondRss.json?.items?.length ?? 0;
        const historyBefore = await api.authed('GET', '/api/arr/history');
        const grabbedBefore = (historyBefore.json?.items ?? []).filter(
          (h) => h.library === 'sonarr' && h.event_type === 'grabbed',
        ).length;
        const rssHitsBefore2nd = swarmHttp.mockState.torznabRssHits;

        const rssRun2 = await api.authed('POST', '/api/arr/tasks/run', {
          body: { task_name: 'rss_sync' },
        });
        assert.equal(rssRun2.status, 200, `Second rss_sync failed: ${rssRun2.rawText}`);
        assert.ok(
          swarmHttp.mockState.torznabRssHits > rssHitsBefore2nd,
          'Second RssSync must poll the RSS feed',
        );

        const acqsAfterSecondRss = await api.authed('GET', '/api/acquisitions');
        const acqCountAfter = acqsAfterSecondRss.json?.items?.length ?? 0;
        const historyAfter = await api.authed('GET', '/api/arr/history');
        const grabbedAfter = (historyAfter.json?.items ?? []).filter(
          (h) => h.library === 'sonarr' && h.event_type === 'grabbed',
        ).length;

        assert.equal(
          acqCountAfter,
          acqCountBefore,
          `rss_seen idempotency failed: 2nd RssSync created duplicate acquisition (${acqCountBefore} -> ${acqCountAfter})`,
        );
        assert.equal(
          grabbedAfter,
          grabbedBefore,
          `rss_seen idempotency failed: 2nd RssSync recorded duplicate grab (${grabbedBefore} -> ${grabbedAfter})`,
        );
        assert.equal(
          severanceTorrent.stats.torrentFileFetches,
          1,
          '2nd RssSync must perform 0 additional .torrent fetches',
        );

        // Also note if single `POST /api/arr/tasks/run` fanned out across both Radarr+Sonarr admins
        if (rssHitsBefore2nd >= 2) {
          backendDiagnostics.push({
            kind: 'run_task_rss_sync_fans_out_twice_across_radarr_and_sonarr_admins',
            detail: `A single POST /api/arr/tasks/run {"task_name":"rss_sync"} polled Torznab RSS ${rssHitsBefore2nd} times because routes/library_admin.rs::run_task iterates all_admins() (Radarr + Sonarr), invoking global EmbeddedArrScheduler::tick_rss() twice per request.`,
          });
        }

        scenarioMetrics.scenario4_autonomous_sonarr_rss = {
          series: 'Severance (2022) S01E01',
          tvdb_id: 371980,
          end_to_end_latency_ms: autonomousSonarrMs,
          pieces: severanceTorrent.numPieces,
          bytes: severanceTorrent.payload.length,
          hardlink_nlink: sevTvStat.nlink,
          shared_inode: sevTvStat.ino === sevSeedStat.ino,
          second_rss_duplicate_grabs: grabbedAfter - grabbedBefore,
          vi_sidecar_written: existsSync(expectedEpisodeViSrt),
        };

        return `e2e=${autonomousSonarrMs} ms, ${severanceTorrent.numPieces} pieces, /tv hardlink nlink=${sevTvStat.nlink} (ino=${sevTvStat.ino}), episode.has_file=true, 2nd RssSync=0 duplicate grabs`;
      },
    );

    // ========================================================================
    // Scenario 5: Corrupt SHA-1 Piece Injection & `librqbit` Hash Rejection /
    //             Retry Recovery (`100% exact SHA-256`)
    // ========================================================================
    await runScenario(
      5,
      'Corrupt SHA-1 Piece #0 Injection & librqbit Hash Rejection / Retry Recovery (100% SHA-256)',
      async () => {
        const ws = await openWsSession(wsUrl, api.getCookie());
        try {
          ws.send({ type: 'subscribe', topic: 'acquisition' });
          await ws.waitForFrame(
            (f) => f.type === 'subscribed' && f.topic === 'acquisition',
            'subscribed:acquisition:s5',
          );

          const t0 = performance.now();
          const createRes = await api.authed('POST', '/api/acquisitions', {
            body: { url: corruptRecoveryTorrent.magnetUri },
          });
          assert.equal(createRes.status, 201, `Start corrupt-piece magnet: ${createRes.rawText}`);
          const acqId = createRes.json.id;

          await ws.waitForFrame(
            (f) =>
              f.type === 'events' &&
              f.topic === 'acquisition' &&
              f.items.some(
                (it) =>
                  it.event?.kind === 'acquisition_changed' &&
                  it.event?.id === acqId &&
                  ['completed', 'failed'].includes(it.event?.state),
              ),
            `acquisition:${acqId}:corrupt-recovery-terminal`,
            35000,
          );
          const recoveryMs = Number((performance.now() - t0).toFixed(1));

          const detail = await api.authed('GET', `/api/acquisitions/${acqId}`);
          assert.equal(
            detail.json?.state,
            'completed',
            `Expected librqbit to recover from corrupt piece #0 and complete, got: ${detail.rawText}`,
          );

          // Verify piece #0 was corrupted on delivery #1, rejected by librqbit's SHA-1 check,
          // re-requested on delivery #2+, and served honestly!
          assert.equal(
            corruptRecoveryTorrent.stats.corruptPiece0Injected,
            1,
            'Seeder must have injected 1 corrupt piece #0 payload',
          );
          assert.ok(
            corruptRecoveryTorrent.stats.piece0Requests >= 2,
            `Expected librqbit to re-request piece #0 after SHA-1 failure (piece0Requests >= 2), got ${corruptRecoveryTorrent.stats.piece0Requests}`,
          );
          assert.ok(
            corruptRecoveryTorrent.stats.honestPiece0Deliveries >= 1,
            'Expected >= 1 honest piece #0 re-delivery',
          );

          // Assert 100% byte-exact SHA-256 on disk (proving zero corrupt bytes survived!)
          const diskFiles = findFilesRecursive(downloadsDir).filter((p) =>
            p.endsWith(corruptRecoveryTorrent.fileName),
          );
          assert.equal(diskFiles.length, 1);
          const diskBuf = readFileSync(diskFiles[0]);
          assert.equal(diskBuf.length, corruptRecoveryTorrent.payload.length);
          const actualSha256 = sha256Hex(diskBuf);
          assert.equal(
            actualSha256,
            corruptRecoveryTorrent.expectedSha256,
            'Recovered file after corrupt piece #0 injection must match 100% exact SHA-256!',
          );

          scenarioMetrics.scenario5_corrupt_piece_recovery = {
            file: corruptRecoveryTorrent.fileName,
            bytes: corruptRecoveryTorrent.payload.length,
            pieces: corruptRecoveryTorrent.numPieces,
            corrupt_piece0_injected: corruptRecoveryTorrent.stats.corruptPiece0Injected,
            piece0_total_requests: corruptRecoveryTorrent.stats.piece0Requests,
            honest_piece0_redeliveries: corruptRecoveryTorrent.stats.honestPiece0Deliveries,
            recovery_ms: recoveryMs,
            sha256: actualSha256,
          };

          return `corrupt piece #0 injected=1 -> rejected -> piece0Requests=${corruptRecoveryTorrent.stats.piece0Requests} (honest redeliveries=${corruptRecoveryTorrent.stats.honestPiece0Deliveries}) in ${recoveryMs} ms, SHA-256=${actualSha256.slice(0, 16)}…`;
        } finally {
          ws.close();
        }
      },
    );

    assert.deepEqual(
      backendDiagnostics,
      [],
      `Expected 0 BitTorrent backend diagnostics after Phase 2 fixes, got: ${JSON.stringify(backendDiagnostics)}`,
    );

    const totalSuiteMs = Number((performance.now() - suiteStarted).toFixed(1));
    console.log('\n==========================================================================');
    console.log('FLASHARR v3.0.0 NATIVE BITTORRENT SWARM & *ARR E2E SUMMARY: 5/5 PASSED');
    console.log('==========================================================================');
    console.log(
      JSON.stringify(
        {
          cold_boot_ms: coldBootMs,
          total_suite_ms: totalSuiteMs,
          scenarios: scenarioMetrics,
          backend_diagnostics: backendDiagnostics,
        },
        null,
        2,
      ),
    );
  } finally {
    if (serverProc && !childState.exited) {
      serverProc.kill('SIGTERM');
      const killDeadline = Date.now() + 4000;
      while (!childState.exited && Date.now() < killDeadline) {
        await sleep(50);
      }
      if (!childState.exited) {
        serverProc.kill('SIGKILL');
      }
    }
    if (seederA) await seederA.close();
    if (seederB) await seederB.close();
    if (swarmHttp) await swarmHttp.close();
    rmSync(tempRoot, { recursive: true, force: true });
  }
}

main().catch((err) => {
  console.error(`\n[v3-bittorrent-swarm-test] SUITE FAILED: ${err?.stack ?? err}`);
  process.exit(1);
});
