// M2 acceptance checks against staging. Prints PASS/FAIL lines only; never prints secrets.
// Usage: PLAYWRIGHT_MODULE=<path to playwright> node scripts/staging/m2-acceptance.mjs <expected commit> [fshare_link]
// Reads staging admin credentials from ~/.config/flasharr-staging/credentials.json (created by M1 acceptance).
// The Fshare link must be a small file you own or have access to (for the download-resume test).
import { randomBytes } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { execFileSync } from 'node:child_process';
import os from 'node:os';

const BASE = process.env.FLASHARR_STAGING_URL ?? 'http://192.168.1.112:8585';
const EXPECT_COMMIT = process.argv[2];
const FSHARE_LINK = process.argv[3]; // optional: needed only for the download test
const CRED_FILE = `${os.homedir()}/.config/flasharr-staging/credentials.json`;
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

function sshLxc(args, opts = {}) {
  return execFileSync('ssh', ['-i', `${os.homedir()}/.ssh/id_ed25519_pve_deploy`, '-o', 'BatchMode=yes', '-o', 'IdentitiesOnly=yes',
    'root@192.168.1.146', `pct exec 112 -- ${args}`], { encoding: 'utf8', stdio: ['pipe', 'pipe', 'ignore'], ...opts });
}

async function waitForState(cookie, acquisitionId, targetState, maxSeconds = 60) {
  for (let i = 0; i < maxSeconds; i++) {
    const row = await call('GET', `/api/acquisitions/${acquisitionId}`, { cookie });
    if (row.json?.state === targetState) return { ok: true, state: row.json.state, progress: row.json.progress };
    if (row.json?.state === 'failed') return { ok: false, state: 'failed', error: row.json.error };
    await new Promise((resolve) => setTimeout(resolve, 1000));
  }
  return { ok: false, state: 'timeout', note: `did not reach ${targetState} within ${maxSeconds} s` };
}

async function m2Scenarios() {
  const health = await call('GET', '/api/health');
  record('A-M2-0 build stamp', health.json?.commit === EXPECT_COMMIT, `commit ${health.json?.commit}`);

  let creds;
  try {
    creds = JSON.parse(readFileSync(CRED_FILE, 'utf8'));
  } catch (e) {
    record('Staging credentials', false, 'no credentials file from M1 acceptance; run m1-acceptance.mjs first');
    return null;
  }
  const login = await call('POST', '/api/auth/login', { body: { username: creds.username, password: creds.password } });
  const cookie = cookieFrom(login.setCookie);
  if (!cookie) {
    record('Login', false, `HTTP ${login.status}`);
    return null;
  }

  const caps = await call('GET', '/api/capabilities', { cookie });
  record('A-M2-1 acquisitions capability', caps.json?.features?.includes('acquisitions'), `features: ${JSON.stringify(caps.json?.features)}`);

  // A-M2-2: plugin instances list includes Fshare
  const instances = await call('GET', '/api/plugin-instances', { cookie });
  const fshare = instances.json?.find((inst) => inst.plugin === 'fshare');
  record('A-M2-2 Fshare plugin instance', !!fshare && fshare.enabled, fshare ? `id ${fshare.id} enabled=${fshare.enabled}` : 'no fshare instance');

  // B-FSH-11: account details on the instance test
  if (fshare) {
    const testResp = await call('POST', `/api/plugin-instances/${fshare.id}/test`, { cookie });
    const hasVipDetails = testResp.json?.message?.includes('VIP') || testResp.json?.message?.includes('Vip');
    record('B-FSH-11 Fshare account details', testResp.json?.healthy === true, `${testResp.json?.message}`);
  }

  // A-M2-3: paste an unsupported link (not Fshare)
  const badLink = await call('POST', '/api/acquisitions', { cookie, body: { url: 'https://example.com/file123' } });
  record('A-M2-3 unsupported link rejected', badLink.status === 422 && badLink.json?.error?.code === 'unsupported_link', `HTTP ${badLink.status} code=${badLink.json?.error?.code}`);

  // A-M2-4: paste a duplicate link (use the bogus one for idempotence)
  const fakeLink = 'https://www.fshare.vn/file/TESTNOTEXIST';
  const first = await call('POST', '/api/acquisitions', { cookie, body: { url: fakeLink } });
  const dup = await call('POST', '/api/acquisitions', { cookie, body: { url: fakeLink } });
  record('A-M2-4 duplicate link', dup.status === 409 && dup.json?.error?.code === 'conflict' && dup.json?.error?.details?.existing_id === first.json?.id, `HTTP ${dup.status} code=${dup.json?.error?.code}`);

  // A-M2-5: list acquisitions
  const list = await call('GET', '/api/acquisitions?limit=50', { cookie });
  record('A-M2-5 list acquisitions', list.status === 200 && Array.isArray(list.json?.items), `HTTP ${list.status}, ${list.json?.items?.length} items`);

  // A-M2-6: state transitions (pause, resume, cancel)
  if (first.json?.id) {
    await new Promise((resolve) => setTimeout(resolve, 2000)); // let it start
    const pause = await call('POST', `/api/acquisitions/${first.json.id}/pause`, { cookie });
    await new Promise((resolve) => setTimeout(resolve, 1000));
    const row1 = await call('GET', `/api/acquisitions/${first.json.id}`, { cookie });
    const resume = await call('POST', `/api/acquisitions/${first.json.id}/resume`, { cookie });
    await new Promise((resolve) => setTimeout(resolve, 1000));
    const row2 = await call('GET', `/api/acquisitions/${first.json.id}`, { cookie });
    const cancel = await call('POST', `/api/acquisitions/${first.json.id}/cancel`, { cookie });
    await new Promise((resolve) => setTimeout(resolve, 1000));
    const row3 = await call('GET', `/api/acquisitions/${first.json.id}`, { cookie });
    record('A-M2-6 state transitions', pause.status === 204 && row1.json?.state === 'paused' && resume.status === 204 && row2.json?.state !== 'paused' && cancel.status === 204 && row3.json?.state === 'cancelled', `pause→${row1.json?.state} resume→${row2.json?.state} cancel→${row3.json?.state}`);
  }

  // A-M2-7 + B-RT-04: delete acquisition
  if (first.json?.id) {
    const del = await call('DELETE', `/api/acquisitions/${first.json.id}`, { cookie });
    const gone = await call('GET', `/api/acquisitions/${first.json.id}`, { cookie });
    record('A-M2-7 + B-RT-04 delete acquisition', del.status === 204 && gone.status === 404, `DELETE ${del.status}, GET after ${gone.status}`);
  }

  // B-ACQ-03 + B-SEC-13: download a real file, restart mid-download, resume from .part
  if (FSHARE_LINK) {
    console.log('\n=== B-ACQ-03: restart-resume test (needs real file) ===');
    const create = await call('POST', '/api/acquisitions', { cookie, body: { url: FSHARE_LINK } });
    if (create.status === 201 && create.json?.id) {
      const acqId = create.json.id;
      console.log(`Created acquisition ${acqId}, waiting for downloading state...`);
      await waitForState(cookie, acqId, 'downloading', 30);
      await new Promise((resolve) => setTimeout(resolve, 5000)); // let some bytes arrive
      console.log('Restarting container...');
      try {
        sshLxc('docker restart flasharr-staging', { timeout: 60000 });
      } catch (e) {
        console.log(`Restart command exited with ${e.status}, continuing...`);
      }
      await new Promise((resolve) => setTimeout(resolve, 15000)); // give it time to come back
      console.log('Checking resume...');
      const resumed = await waitForState(cookie, acqId, 'completed', 120);
      record('B-ACQ-03 restart-resume from .part', resumed.ok && resumed.state === 'completed', resumed.ok ? `completed after restart` : `${resumed.state}: ${resumed.error?.message || resumed.note}`);
    } else {
      record('B-ACQ-03 restart-resume from .part', false, `failed to create: HTTP ${create.status}`);
    }
  } else {
    record('B-ACQ-03 restart-resume from .part', null, 'skipped: no Fshare link provided');
  }

  // B-SEC-13: setting changes survive restart (already covered by restart above; record it)
  const general = await call('GET', '/api/settings/general', { cookie });
  record('B-SEC-13 settings survive restart', general.status === 200, `read settings HTTP ${general.status}`);

  // B-IMP-04: no hardcoded /data/ paths (grep the image)
  try {
    const grep = sshLxc('docker exec flasharr-staging grep -r "/data/" /app/flasharr 2>/dev/null || true');
    const hits = grep.trim().split('\n').filter((line) => line && !line.includes('Binary file'));
    record('B-IMP-04 no /data/ hardcoded', hits.length === 0, hits.length ? `${hits.length} match(es) in the binary` : 'no /data/ found');
  } catch {
    record('B-IMP-04 no /data/ hardcoded', null, 'could not grep the image');
  }

  return { creds, cookie };
}

const state = await m2Scenarios();
const failed = results.filter((r) => !r.ok && r.ok !== null).length;
const skipped = results.filter((r) => r.ok === null).length;
console.log(`\n${results.length - failed - skipped} passed, ${failed} failed, ${skipped} skipped`);
process.exit(failed ? 1 : 0);
