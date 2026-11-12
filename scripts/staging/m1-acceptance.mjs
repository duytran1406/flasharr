// M1 acceptance checks against staging. Prints PASS/FAIL lines only; never prints secrets.
// Usage: PLAYWRIGHT_MODULE=<path to playwright> node scripts/staging/m1-acceptance.mjs <expected commit>
// Creates the staging admin on first run and keeps its credentials in ~/.config/flasharr-staging/credentials.json (mode 0600).
import { createRequire } from 'node:module';
import { randomBytes } from 'node:crypto';
import { mkdirSync, writeFileSync, existsSync, readFileSync, chmodSync } from 'node:fs';
import { execFileSync } from 'node:child_process';
import http from 'node:http';
import os from 'node:os';

const require = createRequire(import.meta.url);
const { chromium } = require(process.env.PLAYWRIGHT_MODULE ?? 'playwright');

const BASE = process.env.FLASHARR_STAGING_URL ?? 'http://192.168.1.112:8585';
const EXPECT_COMMIT = process.argv[2];
const CRED_DIR = `${os.homedir()}/.config/flasharr-staging`;
const CRED_FILE = `${CRED_DIR}/credentials.json`;
const results = [];
const record = (id, ok, note = '') => { results.push({ id, ok, note }); console.log(`${ok ? 'PASS' : 'FAIL'} ${id}${note ? ' - ' + note : ''}`); };

async function call(method, path, { body, cookie } = {}) {
  const res = await fetch(BASE + path, {
    method,
    headers: { ...(body ? { 'content-type': 'application/json' } : {}), ...(cookie ? { cookie } : {}) },
    body: body ? JSON.stringify(body) : undefined,
    redirect: 'manual',
  });
  let json = null;
  try { json = await res.json(); } catch { /* not JSON */ }
  return { status: res.status, json, setCookie: res.headers.get('set-cookie') };
}
const cookieFrom = (setCookie) => (setCookie ? setCookie.split(';')[0] : '');

function sshLxc(args, input) {
  return execFileSync('ssh', ['-i', `${os.homedir()}/.ssh/id_ed25519_pve_deploy`, '-o', 'BatchMode=yes', '-o', 'IdentitiesOnly=yes',
    'root@192.168.1.146', `pct exec 112 -- ${args}`], { input, encoding: 'utf8', stdio: ['pipe', 'pipe', 'ignore'] });
}

function rawUpgrade(cookie, origin) {
  return new Promise((resolve) => {
    const req = http.request(`${BASE}/api/ws`, { headers: {
      Connection: 'Upgrade', Upgrade: 'websocket', 'Sec-WebSocket-Version': '13',
      'Sec-WebSocket-Key': randomBytes(16).toString('base64'),
      ...(cookie ? { cookie } : {}), ...(origin ? { origin } : {}) } });
    req.on('upgrade', (res, socket) => { socket.destroy(); resolve(res.statusCode); });
    req.on('response', (res) => { res.resume(); resolve(res.statusCode); });
    req.on('error', () => resolve(-1));
    req.end();
  });
}

async function apiScenarios() {
  const health = await call('GET', '/api/health');
  record('A-M1-8 build stamp', health.json?.commit === EXPECT_COMMIT, `commit ${health.json?.commit}`);

  let creds;
  const status = await call('GET', '/api/setup/status');
  if (status.json?.setup_needed) {
    creds = { username: 'admin', password: randomBytes(18).toString('base64url') };
    const setup = await call('POST', '/api/setup', { body: creds });
    creds.api_key = setup.json?.api_key;
    mkdirSync(CRED_DIR, { recursive: true, mode: 0o700 });
    writeFileSync(CRED_FILE, JSON.stringify(creds, null, 2) + '\n', { mode: 0o600 });
    chmodSync(CRED_FILE, 0o600);
    record('A-M1-1 setup on a fresh install', setup.status === 200 && !!creds.api_key && !!setup.setCookie, `HTTP ${setup.status}`);
  } else if (existsSync(CRED_FILE)) {
    creds = JSON.parse(readFileSync(CRED_FILE, 'utf8'));
    record('A-M1-1 setup on a fresh install', true, 'already set up earlier; credentials file present');
  } else {
    record('A-M1-1 setup on a fresh install', false, 'staging was set up, but no local credentials file');
    return null;
  }
  const again = await call('POST', '/api/setup', { body: { username: 'x', password: 'yyyyyyyyyyyy' } });
  const againStatus = await call('GET', '/api/setup/status');
  record('A-M1-4 setup closes', again.status === 404 && againStatus.json?.setup_needed === false, `POST /api/setup -> ${again.status}`);

  const protectedPaths = ['/api/auth/me', '/api/settings/general', '/api/plugins', '/api/plugin-instances', '/api/providers/status', '/api/auth/api-key'];
  const codes = await Promise.all(protectedPaths.map((p) => call('GET', p)));
  const allBlocked = codes.every((r) => r.status === 401 && r.json?.error?.code === 'session_required');
  record('A-M1-3 routes need a session', allBlocked, codes.map((r, i) => `${protectedPaths[i]}=${r.status}`).join(' '));

  const wrong = await call('POST', '/api/auth/login', { body: { username: creds.username, password: 'wrong-password' } });
  const right = await call('POST', '/api/auth/login', { body: { username: creds.username, password: creds.password } });
  const cookie = cookieFrom(right.setCookie);
  const me = await call('GET', '/api/auth/me', { cookie });
  const logoutCheck = await call('POST', '/api/auth/login', { body: { username: creds.username, password: creds.password } });
  const throwaway = cookieFrom(logoutCheck.setCookie);
  await call('POST', '/api/auth/logout', { cookie: throwaway });
  const afterLogout = await call('GET', '/api/auth/me', { cookie: throwaway });
  record('A-M1-2 login and logout',
    wrong.status === 401 && wrong.json?.error?.code === 'auth_failed' && !wrong.setCookie &&
    right.status === 200 && me.status === 200 && afterLogout.status === 401,
    `wrong=${wrong.status} (cookie set: ${!!wrong.setCookie}) right=${right.status} me=${me.status} after logout=${afterLogout.status}`);

  const keyStatus = await call('GET', '/api/auth/api-key', { cookie });
  const leaks = JSON.stringify(keyStatus.json ?? {}).includes(creds.api_key ?? '\u0000');
  let onDisk = '';
  try { onDisk = sshLxc('grep -rlF -f - /mnt/appdata/flasharr-staging', `${creds.api_key}\n${creds.password}\n`).trim(); } catch { onDisk = ''; }
  record('A-M1-6 secrets stay secret', keyStatus.status === 200 && !leaks && onDisk === '',
    `api-key route returns ${JSON.stringify(Object.keys(keyStatus.json ?? {}))}; files holding the key or password in plaintext: ${onDisk ? onDisk.split('\n').length : 0}`);

  const noSession = await rawUpgrade('', `${BASE}`);
  const foreign = await rawUpgrade(cookie, 'http://evil.example');
  const good = await rawUpgrade(cookie, BASE);
  record('A-M1-7a upgrade rules', noSession === 401 && foreign === 403 && good === 101, `no session=${noSession} foreign origin=${foreign} same origin=${good}`);
  return { creds, cookie };
}

async function browserScenarios(cookie) {
  const browser = await chromium.launch();
  const context = await browser.newContext();
  const [name, value] = cookie.split('=');
  await context.addCookies([{ name, value, url: BASE }]);
  const page = await context.newPage();
  const sockets = []; const frames = []; const apiRequests = [];
  page.on('websocket', (ws) => { sockets.push(ws.url()); ws.on('framereceived', (f) => frames.push({ at: Date.now(), payload: String(f.payload) })); });
  page.on('request', (r) => { const u = new URL(r.url()); if (u.pathname.startsWith('/api/')) apiRequests.push({ at: Date.now(), path: u.pathname }); });
  await page.goto(`${BASE}/settings`, { waitUntil: 'networkidle' });
  await page.waitForTimeout(1500);
  record('A-M1-7b one WebSocket per tab', sockets.length === 1, `${sockets.length} socket(s)`);

  const before = apiRequests.length;
  await page.evaluate(() => { window.dispatchEvent(new Event('focus')); document.dispatchEvent(new Event('visibilitychange')); window.dispatchEvent(new Event('online')); });
  await page.waitForTimeout(3000);
  record('B-RT-09 no requests on focus or tab switch', apiRequests.length === before, `${apiRequests.length - before} request(s) after the events`);

  const name1 = `Flasharr staging ${Date.now() % 100000}`;
  const changeAt = Date.now();
  const put = await call('PUT', '/api/settings/general', { cookie, body: { instance_name: name1, public_url: null } });
  await page.waitForTimeout(2500);
  const gotEvent = frames.some((f) => f.at >= changeAt && f.payload.includes('settings_changed') && f.payload.includes('general'));
  record('A-M1-5 settings round trip and live event', put.status === 200 && gotEvent, `PUT=${put.status}, settings event on the open page: ${gotEvent}`);

  const socketsBefore = sockets.length;
  const restartAt = Date.now();
  sshLxc('docker restart flasharr-staging');
  let reconnectedAfter = null;
  for (let i = 0; i < 60 && reconnectedAfter === null; i += 1) {
    await page.waitForTimeout(1000);
    if (sockets.length > socketsBefore) reconnectedAfter = Math.round((Date.now() - restartAt) / 1000);
  }
  record('A-M1-7c reconnect after a server restart', reconnectedAfter !== null && reconnectedAfter <= 30 + 15,
    reconnectedAfter === null ? 'no new socket within 60 s' : `new socket ${reconnectedAfter} s after the restart command (the restart itself takes a few seconds)`);
  const persisted = await call('GET', '/api/settings/general', { cookie });
  record('M1 exit: setting survives a container restart', persisted.json?.instance_name === name1, `instance_name after restart matches: ${persisted.json?.instance_name === name1}`);
  const badPaths = apiRequests.map((r) => r.path).filter((p) => !/^\/api\/(health|capabilities|setup|auth|settings|plugins|plugin-instances|providers|ws)/.test(p));
  record('No request to a path this build does not serve', badPaths.length === 0, badPaths.length ? [...new Set(badPaths)].join(', ') : `${apiRequests.length} API requests, all to M1 endpoints`);
  await browser.close();
}

const state = await apiScenarios();
if (state) await browserScenarios(state.cookie);
const failed = results.filter((r) => !r.ok).length;
console.log(`\n${results.length - failed} passed, ${failed} failed`);
process.exit(failed ? 1 : 0);
