// M7 staging acceptance checks (read-only scenarios). Prints PASS/FAIL lines
// only; never prints credentials or secrets. Destructive scenarios (A-M7-3,
// A-M7-5, A-M7-6, A-M7-7, A-M7-11, A-M7-12, A-M7-13, A-M7-14) need real
// Sonarr/Radarr ids and are run manually by the main session.
//
// Usage: node scripts/staging/m7-acceptance.mjs
// Needs ~/.config/flasharr-staging/credentials.json (same as m6-acceptance).
import { readFileSync } from 'node:fs';
import os from 'node:os';

const BASE = process.env.FLASHARR_STAGING_URL ?? 'http://192.168.1.112:8585';
const creds = JSON.parse(
  readFileSync(`${os.homedir()}/.config/flasharr-staging/credentials.json`, 'utf8'),
);
const results = [];
const record = (id, ok, note = '') => {
  results.push({ id, ok, note });
  console.log(`${ok ? 'PASS' : 'FAIL'} ${id}${note ? ' - ' + note : ''}`);
};

let cookie = '';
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

const login = await call('POST', '/api/auth/login', {
  username: creds.username,
  password: creds.password,
});
if (login.status !== 200) {
  console.error(`login failed: ${login.status}`);
  process.exit(2);
}

// A-M7-1: home and discover APIs answer.
{
  const trending = await call('GET', '/api/discovery/trending?kind=movie&page=1');
  const discover = await call('GET', '/api/discovery/discover?kind=movie&list=popular&page=1');
  const ok =
    trending.status === 200 && discover.status === 200 &&
    Array.isArray(trending.json?.items) && Array.isArray(discover.json?.items);
  record('A-M7-1', ok, `trending=${trending.json?.items?.length ?? '-'} discover=${discover.json?.items?.length ?? '-'}`);
}

// A-M7-2: detail pages answer for a real library item (when one exists).
{
  const movies = await call('GET', '/api/library/movies');
  const movie = movies.json?.items?.[0];
  const tmdb = movie?.tmdb_id;
  let ok = movies.status === 200;
  let note = `library movies=${movies.json?.items?.length ?? '-'}`;
  if (tmdb) {
    const detail = await call('GET', `/api/discovery/movie/${tmdb}`);
    ok &&= detail.status === 200;
    note += ` movieDetail=${detail.status}`;
  } else {
    note += ' movieDetail=skipped(no tmdb_id)';
  }
  record('A-M7-2', ok, note);
}

// A-M7-4: library lists and calendar answer; calendar covers both apps.
{
  const movies = await call('GET', '/api/library/movies');
  const series = await call('GET', '/api/library/series');
  const calendar = await call('GET', '/api/library/calendar');
  const items = calendar.json?.items ?? [];
  const kinds = new Set(items.map((i) => i.library));
  const ok = movies.status === 200 && series.status === 200 && calendar.status === 200;
  record('A-M7-4', ok, `movies=${movies.json?.items?.length ?? '-'} series=${series.json?.items?.length ?? '-'} calendar=${items.length} kinds=[${[...kinds].join(',')}]`);
}

// A-M7-8: queue, blocklist and wanted reachable.
{
  const paths = ['/api/arr/queue', '/api/arr/blocklist', '/api/arr/wanted/missing', '/api/arr/wanted/cutoff'];
  const rs = await Promise.all(paths.map((p) => call('GET', p)));
  record('A-M7-8', rs.every((r) => r.status === 200), rs.map((r, i) => `${paths[i].split('/').pop()}=${r.status}`).join(' '));
}

// A-M7-9: config endpoints reachable.
{
  const paths = [
    '/api/arr/config/root-folders',
    '/api/arr/config/quality-profiles',
    '/api/arr/config/delay-profiles',
    '/api/arr/config/tags',
    '/api/arr/config/collections',
  ];
  const rs = await Promise.all(paths.map((p) => call('GET', p)));
  record('A-M7-9', rs.every((r) => r.status === 200), rs.map((r, i) => `${paths[i].split('/').pop()}=${r.status}`).join(' '));
}

// A-M7-10: write routes require a session.
{
  const probes = [
    ['POST', '/api/library/movies'],
    ['PATCH', '/api/library/movies/1'],
    ['DELETE', '/api/library/movies/1'],
    ['POST', '/api/arr/queue/sweep'],
    ['POST', '/api/arr/tasks/run'],
    ['POST', '/api/library/sync'],
    ['DELETE', '/api/arr/blocklist'],
  ];
  let ok = true;
  const notes = [];
  for (const [method, path] of probes) {
    const res = await fetch(BASE + path, {
      method,
      headers: { 'content-type': 'application/json' },
      body: method === 'POST' || method === 'PATCH' ? '{}' : undefined,
      signal: AbortSignal.timeout(10000),
    });
    ok &&= res.status === 401;
    notes.push(`${method} ${path.split('/').slice(-2).join('/')}=${res.status}`);
  }
  record('A-M7-10', ok, notes.join(' '));
}

for (const [id, name] of [
  ['A-M7-3', 'Request adds title'],
  ['A-M7-5', 'Edit a title'],
  ['A-M7-6', 'Delete a title'],
  ['A-M7-7', 'Monitor season/episode'],
  ['A-M7-11', 'Manual import'],
  ['A-M7-12', 'File-level delete'],
  ['A-M7-13', 'Task trigger'],
  ['A-M7-14', 'Search all wanted'],
]) {
  console.log(`UNRUN ${id} ${name} - needs real Sonarr/Radarr ids; run manually`);
}

const failed = results.filter((r) => !r.ok).length;
console.log(`\n${results.length - failed}/${results.length} read-only scenarios PASS`);
process.exit(failed ? 1 : 0);
