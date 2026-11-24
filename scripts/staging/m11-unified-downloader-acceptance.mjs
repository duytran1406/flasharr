// M11 staging acceptance (unified self-managed downloader). Prints PASS/FAIL/
// UNRUN lines only; never prints credentials or links.
//
// Usage:
//   PLAYWRIGHT_MODULE=<path to playwright> node scripts/staging/m11-unified-downloader-acceptance.mjs
//
// Inputs (all optional; a scenario without its input is UNRUN, never FAIL):
//   FLASHARR_STAGING_URL     default http://192.168.1.112:8585
//   M11_FSHARE_URL           a large Fshare file you own (scenarios 1 and 2)
//   M11_FSHARE_SHA256        its expected sha256 (scenario 2, optional)
//   M11_TORRENT_HASH         40-hex v1 info hash of a well-seeded torrent (scenario 3)
//   M11_TORRENT_MAGNET       the magnet for that hash (scenario 3)
//
// Credentials come from ~/.config/flasharr-staging/credentials.json (M1
// acceptance) and are never printed. Container access uses the deploy key and
// `pct exec 112`, exactly as m2-acceptance.mjs does.
import { createRequire } from 'node:module';
import { readFileSync } from 'node:fs';
import { execFileSync } from 'node:child_process';
import os from 'node:os';

const require = createRequire(import.meta.url);
const { chromium } = require(process.env.PLAYWRIGHT_MODULE ?? 'playwright');

const BASE = process.env.FLASHARR_STAGING_URL ?? 'http://192.168.1.112:8585';
const CONTAINER = 'flasharr-staging';
const DOWNLOAD_ROOT = '/appData/downloads';
const FSHARE_URL = process.env.M11_FSHARE_URL ?? '';
const FSHARE_SHA256 = (process.env.M11_FSHARE_SHA256 ?? '').toLowerCase();
const TORRENT_HASH = (process.env.M11_TORRENT_HASH ?? '').toLowerCase();
const TORRENT_MAGNET = process.env.M11_TORRENT_MAGNET ?? '';

const results = [];
const record = (id, ok, note = '') => {
  results.push({ id, ok, note });
  console.log(`${ok === null ? 'UNRUN' : ok ? 'PASS' : 'FAIL'} ${id}${note ? ' - ' + note : ''}`);
};
const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

let cookie = '';
let runningId = '';
async function call(method, path, body) {
  const res = await fetch(BASE + path, {
    method,
    headers: {
      ...(body ? { 'content-type': 'application/json' } : {}),
      ...(cookie ? { cookie } : {}),
    },
    body: body ? JSON.stringify(body) : undefined,
    signal: AbortSignal.timeout(60000),
  });
  let json = null;
  try {
    json = await res.json();
  } catch {
    /* not JSON */
  }
  const set = res.headers.get('set-cookie');
  if (set) cookie = set.split(';')[0];
  return { status: res.status, json };
}

/** Runs a command inside the staging container. Returns stdout, or '' on error. */
function inContainer(command) {
  try {
    return execFileSync(
      'ssh',
      [
        '-i', `${os.homedir()}/.ssh/id_ed25519_pve_deploy`,
        '-o', 'BatchMode=yes', '-o', 'IdentitiesOnly=yes',
        'root@192.168.1.146',
        `pct exec 112 -- docker exec ${CONTAINER} sh -c ${JSON.stringify(command)}`,
      ],
      { encoding: 'utf8', stdio: ['pipe', 'pipe', 'ignore'], timeout: 60000 },
    ).trim();
  } catch {
    return '';
  }
}

function restartContainer() {
  try {
    execFileSync(
      'ssh',
      [
        '-i', `${os.homedir()}/.ssh/id_ed25519_pve_deploy`,
        '-o', 'BatchMode=yes', '-o', 'IdentitiesOnly=yes',
        'root@192.168.1.146',
        `pct exec 112 -- docker restart ${CONTAINER}`,
      ],
      { stdio: ['pipe', 'pipe', 'ignore'], timeout: 120000 },
    );
    return true;
  } catch {
    return false;
  }
}

async function waitFor(predicate, seconds) {
  for (let i = 0; i < seconds; i++) {
    const value = await predicate();
    if (value !== undefined) return value;
    await sleep(1000);
  }
  return null;
}

async function stateOf(id) {
  return (await call('GET', `/api/acquisitions/${id}`)).json;
}

// ---- login -----------------------------------------------------------------
const creds = JSON.parse(
  readFileSync(`${os.homedir()}/.config/flasharr-staging/credentials.json`, 'utf8'),
);
const login = await call('POST', '/api/auth/login', {
  username: creds.username,
  password: creds.password,
});
if (login.status !== 200) {
  console.error(`login failed: ${login.status}`);
  process.exit(2);
}

// ---- 1. segmented download: >= 2 concurrent connections observed -----------
// The engine writes an FSRG sidecar beside the .part only in segmented mode.
// Header + 2 x 24-byte segment records proves the probe saw range support and
// workers split the file.
if (!FSHARE_URL) {
  record('A-M11-1 segmented download with >=2 connections', null, 'set M11_FSHARE_URL');
} else {
  const created = await call('POST', '/api/acquisitions', { url: FSHARE_URL });
  runningId = created.json?.id ?? '';
  if (created.status !== 201 || !runningId) {
    record('A-M11-1 segmented download with >=2 connections', false, `create HTTP ${created.status}`);
  } else {
    const sidecar = await waitFor(async () => {
      const out = inContainer(`find ${DOWNLOAD_ROOT} -name '*.segrecord' 2>/dev/null | head -1`);
      if (!out) return undefined;
      const size = Number(inContainer(`stat -c %s ${JSON.stringify(out)}`) || 0);
      return size >= 12 + 48 ? { size } : undefined;
    }, 90);
    record(
      'A-M11-1 segmented download with >=2 connections',
      sidecar !== null,
      sidecar ? `sidecar with ${(sidecar.size - 12) / 24} segments` : 'no multi-segment sidecar within 90 s',
    );
    if (!FSHARE_SHA256) {
      await call('DELETE', `/api/acquisitions/${runningId}`);
      runningId = '';
    }
  }
}

// ---- 2. kill mid-download, restart, resume from sidecar, hash matches ------
if (!FSHARE_URL || !FSHARE_SHA256) {
  record('A-M11-2 restart resumes from the segment sidecar', null, 'set M11_FSHARE_URL and M11_FSHARE_SHA256');
  record('A-M11-2 completed file matches the expected sha256', null, 'set M11_FSHARE_SHA256');
} else if (!runningId) {
  record('A-M11-2 restart resumes from the segment sidecar', false, 'no running acquisition from scenario 1');
  record('A-M11-2 completed file matches the expected sha256', false, 'no running acquisition from scenario 1');
} else {
  await sleep(3000);
  const before = await stateOf(runningId);
  const restarted = restartContainer();
  const resumed = await waitFor(async () => {
    const row = await stateOf(runningId);
    if (!row) return undefined;
    return ['completed', 'failed'].includes(row.state) ? row : undefined;
  }, 300);
  const sidecarsLeft = inContainer(
    `find ${DOWNLOAD_ROOT} -name '*.segrecord' 2>/dev/null | wc -l`,
  );
  record(
    'A-M11-2 restart resumes from the segment sidecar',
    restarted && resumed?.state === 'completed' && (before?.progress?.done_bytes ?? 0) > 0 && sidecarsLeft === '0',
    `before=${before?.progress?.done_bytes ?? 0}B after=${resumed?.state ?? 'timeout'} sidecars=${sidecarsLeft || '?'}`,
  );
  const finalPath = resumed?.files?.[0]?.placed_path ?? '';
  const digest = finalPath
    ? inContainer(`sha256sum ${JSON.stringify(finalPath)} 2>/dev/null | cut -d' ' -f1`)
    : '';
  record(
    'A-M11-2 completed file matches the expected sha256',
    digest.toLowerCase() === FSHARE_SHA256,
    digest ? `sha256=${digest.toLowerCase()}` : 'no final file path or hash available',
  );
  await call('DELETE', `/api/acquisitions/${runningId}`);
  runningId = '';
}

// ---- 3. magnet completes natively, qBittorrent not involved ---------------
// SABnzbd's addfile is the only route that accepts a torrent locator; the fake
// NZB carries the info hash. The route checks `X-Api-Key` (or `apikey` query)
// against the indexer key; the script looks it up under `creds.api_key` in the
// staging credentials file. A completed acquisition whose source kind is
// `torrent` and whose state is `completed` proves the native path works.
const SAB_API_KEY = creds.api_key ?? '';
if (!TORRENT_HASH || !SAB_API_KEY) {
  record(
    'A-M11-3 magnet completes natively',
    null,
    !TORRENT_HASH
      ? 'set M11_TORRENT_HASH (and M11_TORRENT_MAGNET)'
      : 'add creds.api_key to ~/.config/flasharr-staging/credentials.json (POST /api/auth/api-key/rotate once)',
  );
} else {
  // Build <meta type="tracker"> lines from the magnet's tr= params. Private
  // trackers need these or the engine has no peers to reach. URL-decoded so
  // the NZB carries the bare announce URL the engine expects.
  const trackers = TORRENT_MAGNET
    ? [...TORRENT_MAGNET.matchAll(/[?&]tr=([^&]+)/g)]
        .map((m) => decodeURIComponent(m[1]))
        .map((t) => `        <meta type="tracker">${t}</meta>`)
        .join('\n')
    : '';
  const trackerBlock = trackers ? `${trackers}\n` : '';
  const nzb = `<?xml version="1.0" encoding="UTF-8"?>
<nzb xmlns="http://www.newznab.com/DTD/2010/nzb">
    <head>
        <meta type="torrent_info_hash">${TORRENT_HASH}</meta>
        <meta type="title">m11 acceptance torrent</meta>
        <meta type="category">Movies</meta>
${trackerBlock}    </head>
    <file poster="Flasharr" date="1706534400" subject="Torrent_Download">
        <groups><group>alt.binaries.test</group></groups>
        <segments><segment bytes="1" number="1">fake</segment></segments>
    </file>
</nzb>`;
  const form = new FormData();
  // Only nzbfile — the server's read_nzb returns the first field named
  // `name` or `nzbfile`, so a leading `name` text field would be read as
  // the NZB content and fail decode.
  form.set('nzbfile', new Blob([nzb], { type: 'application/x-nzb' }), 'm11-acceptance.nzb');
  const res = await fetch(`${BASE}/sabnzbd/api?mode=addfile&apikey=${encodeURIComponent(SAB_API_KEY)}`, {
    method: 'POST',
    headers: { ...(cookie ? { cookie } : {}), 'X-Api-Key': SAB_API_KEY },
    body: form,
    signal: AbortSignal.timeout(60000),
  });
  const body = await res.json().catch(() => null);
  const id = body?.nzo_ids?.[0];
  if (!id) {
    record('A-M11-3 magnet completes natively', false, `addfile HTTP ${res.status}`);
  } else {
    const done = await waitFor(async () => {
      const row = await stateOf(id);
      if (!row) return undefined;
      if (['completed', 'failed'].includes(row.state)) return row;
      return undefined;
    }, 600);
    record(
      'A-M11-3 magnet completes natively',
      done?.state === 'completed' && done?.source?.kind === 'torrent',
      `state=${done?.state ?? 'timeout'} source=${done?.source?.kind ?? '?'}`,
    );
    await call('DELETE', `/api/acquisitions/${id}`);
  }
}

// ---- 4 & 5. browser: no qBittorrent rows on /downloads; torrents and health
const browser = await chromium.launch({ headless: true });
try {
  const context = await browser.newContext();
  const idx = cookie.indexOf('=');
  await context.addCookies([
    { name: cookie.slice(0, idx), value: cookie.slice(idx + 1), url: BASE },
  ]);

  // 4: the downloads table has no torrent rows. Native torrent acquisitions
  // appear as ordinary rows; the old "torrent" source chip with a hash and the
  // "→ Torrents" link-out must be gone from this page.
  const downloads = await context.newPage();
  await downloads.goto(`${BASE}/downloads`, { waitUntil: 'domcontentloaded' });
  await downloads.waitForSelector('[data-download-id], .transfer-row, .download-card-mobile, .queue-empty', {
    timeout: 30000,
  }).catch(() => {});
  const torrentRows = await downloads.locator('tr.torrent-row, .torrent-mobile-card, a.torrent-linkout').count();
  record('A-M11-4 downloads page shows no qBittorrent rows', torrentRows === 0, `${torrentRows} torrent-specific rows/links`);

  // 5a: the torrents page still lists the external client's torrents.
  const torrentsPage = await context.newPage();
  await torrentsPage.goto(`${BASE}/torrents`, { waitUntil: 'domcontentloaded' });
  const torrentsBody = await torrentsPage
    .waitForSelector('body', { timeout: 30000 })
    .then(() => torrentsPage.innerText('body'))
    .catch(() => '');
  record(
    'A-M11-5 torrents page renders',
    torrentsBody.length > 0 && !/not in this build/i.test(torrentsBody),
    `${torrentsBody.length} chars of page text`,
  );

  // 5b: dashboard integration health renders (no permanent error banner).
  const dashboard = await context.newPage();
  await dashboard.goto(`${BASE}/`, { waitUntil: 'domcontentloaded' });
  await dashboard.waitForSelector('body', { timeout: 30000 }).catch(() => {});
  const dashBody = await dashboard.innerText('body').catch(() => '');
  record(
    'A-M11-5 dashboard integration health renders',
    dashBody.length > 0 && !/not in this build/i.test(dashBody),
    `${dashBody.length} chars of page text`,
  );
} finally {
  await browser.close();
}

const failed = results.filter((r) => r.ok === false).length;
const unrun = results.filter((r) => r.ok === null).length;
console.log(
  `\n${results.length - failed - unrun}/${results.length} scenarios PASS` +
    (unrun ? `, ${unrun} UNRUN` : '') +
    (failed ? `, ${failed} FAIL` : ''),
);
process.exit(failed ? 1 : 0);
