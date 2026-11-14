// M3 staging smoke: authenticated sessions, replay, cancellation, secret-free rows.
// Usage: PLAYWRIGHT_MODULE=<installed playwright> node scripts/staging/m3-acceptance.mjs <commit>
// No production requests, downloads, plugin changes, or credentials in output.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import os from 'node:os';

const base = process.env.FLASHARR_STAGING_URL ?? 'http://192.168.1.112:8585';
const expected = process.argv[2];
assert(expected, 'Expected commit argument required');
const { chromium } = createRequire(import.meta.url)(process.env.PLAYWRIGHT_MODULE ?? 'playwright');
const results = [];
function record(id, ok, note = '') {
  results.push(ok);
  console.log(`${ok ? 'PASS' : 'FAIL'} ${id}${note ? ` - ${note}` : ''}`);
}
const credentials = JSON.parse(readFileSync(`${os.homedir()}/.config/flasharr-staging/credentials.json`, 'utf8'));
let cookie = '';
async function call(method, path, body) {
  const response = await fetch(base + path, {
    method, headers: { cookie, ...(body ? { 'content-type': 'application/json' } : {}) },
    body: body ? JSON.stringify(body) : undefined, signal: AbortSignal.timeout(60000),
  });
  const json = await response.json().catch(() => null);
  return { status: response.status, json, cookie: response.headers.get('set-cookie')?.split(';')[0] };
}
const health = await call('GET', '/api/health');
record('M3 build stamp', health.json?.commit === expected);
const login = await call('POST', '/api/auth/login', { username: credentials.username, password: credentials.password });
cookie = login.cookie ?? '';
assert(cookie, 'Staging login failed');
const caps = await call('GET', '/api/capabilities');
record('M3 search capability', caps.json?.features?.includes('search') === true);
const plugins = await call('GET', '/api/plugin-instances');
const configured = new Set((plugins.json ?? []).filter(p => p.enabled).map(p => p.plugin));
console.log(`INFO configured search integrations: ${['fshare', 'prowlarr', 'stremio'].filter(p => configured.has(p)).join(', ') || 'none'}`);

const browser = await chromium.launch({ headless: true });
const context = await browser.newContext();
const separator = cookie.indexOf('=');
await context.addCookies([{ name: cookie.slice(0, separator), value: cookie.slice(separator + 1), url: base }]);
const page = await context.newPage();
const browserErrors = [];
page.on('pageerror', () => browserErrors.push(true));
try {
  await page.goto(`${base}/search`, { waitUntil: 'networkidle' });
  record('M3 reachable search page', await page.locator('form').count() > 0);
  for (const [width, label] of [[1280, 'desktop'], [390, 'phone']]) {
    await page.setViewportSize({ width, height: 850 });
    const fits = await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth);
    record(`M3 ${label} page fits`, fits);
  }
  await page.getByLabel('Title', { exact: true }).fill('Inception');
  await page.getByRole('button', { name: 'Search sources', exact: true }).click();
  await page.getByRole('dialog').waitFor();
  record('M3 dialog opens from title form', await page.getByRole('dialog').count() === 1);
  const dialogFits = await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth);
  record('M3 phone dialog fits', dialogFits);
  if (process.env.M3_SCREENSHOT) await page.screenshot({ path: process.env.M3_SCREENSHOT, fullPage: true });
  await page.getByRole('dialog').getByRole('combobox').selectOption('Size');
  await page.getByRole('dialog').getByRole('combobox').selectOption('Best');
  await page.getByRole('button', { name: 'Close', exact: true }).click();
  await page.getByRole('dialog').waitFor({ state: 'hidden' });
  record('M3 dialog closes without reopening', await page.getByRole('dialog').count() === 0);
  const titles = ['Inception', 'Interstellar', 'Dune', 'Avatar', 'Severance', 'Eragon'];
  for (const title of titles) {
    const created = await call('POST', '/api/searches', {
      media: { type: 'movie', tmdb: null, tvdb: null, imdb: null, title, year: null },
      target: { kind: 'movie' },
    });
    record(`M3 session start ${title}`, created.status === 201 && !!created.json?.topic);
    if (created.status !== 201 || !created.json?.id) continue;
    const id = created.json.id;
    try {
      const frames = await page.evaluate(async ({ topic }) => {
        return await new Promise((resolve) => {
          const ws = new WebSocket(`${location.protocol === 'https:' ? 'wss:' : 'ws:'}//${location.host}/api/ws`);
          const events = [];
          const timer = setTimeout(() => { ws.close(); resolve({ events, done: false }); }, 65000);
          ws.onopen = () => ws.send(JSON.stringify({ type: 'subscribe', topic, after: 0 }));
          ws.onmessage = ({ data }) => {
            const frame = JSON.parse(String(data));
            if (frame.type === 'ping') ws.send(JSON.stringify({ type: 'pong' }));
            if (frame.type !== 'events') return;
            events.push(...frame.items.map(i => i.event));
            if (events.some(e => e.kind === 'search_done')) {
              clearTimeout(timer); ws.close(); resolve({ events, done: true });
            }
          };
          ws.onerror = () => { clearTimeout(timer); ws.close(); resolve({ events, done: false }); };
        });
      }, { topic: created.json.topic });
      const status = await call('GET', `/api/searches/${id}`);
      const rows = status.json?.rows ?? [];
      const wireRows = frames.events.filter(e => e.kind === 'search_candidates').flatMap(e => e.rows);
      const safe = [...rows, ...wireRows].every(row => !/(https?:\/\/|magnet:|api[_-]?key[=:])/i.test(JSON.stringify(row)));
      record(`M3 replay and finish ${title}`, frames.done && status.status === 200);
      if (title === 'Eragon') record('B-FSH-03 cached movie is searchable', rows.length > 0);
      record(`A-M3-5 no download URLs ${title}`, safe);
      console.log(`INFO ${title}: ${rows.length} groups, ${status.json?.sources?.length ?? 0} source states`);
      const unknown = await call('POST', `/api/searches/${id}/grab`, { candidate: 'missing-candidate' });
      record(`M3 unknown grab ${title}`, unknown.status === 404);
    } finally {
      const cancelled = await call('DELETE', `/api/searches/${id}`);
      const after = await call('GET', `/api/searches/${id}`);
      record(`A-M3-6 cancel ${title}`, cancelled.status === 204 && (after.status === 404 || after.json?.state === 'cancelled'));
    }
  }
  record('M3 no browser exceptions', browserErrors.length === 0);
  console.log('BLOCKED A-M3-7: production comparison requires explicit production access approval; no production requests made.');
  if (!configured.has('prowlarr')) console.log('BLOCKED B-SRCH-03: Prowlarr not configured on staging.');
  if (!configured.has('stremio')) console.log('BLOCKED B-SRCH-26: three Stremio add-ons not configured on staging.');
} finally {
  await browser.close();
}
console.log(`${results.filter(Boolean).length} passed, ${results.filter(ok => !ok).length} failed; smoke only, not full M3 acceptance`);
process.exitCode = results.every(Boolean) ? 0 : 1;
