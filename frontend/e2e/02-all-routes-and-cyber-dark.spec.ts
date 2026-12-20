import {
  assertCyberDarkBackground,
  attachStrictDiagnostics,
  bootstrapAuthenticatedContext,
  expect,
  test,
  waitForAppShellReady,
} from './fixtures';

interface RouteCheck {
  path: string;
  readySelector: string;
  expectedText?: RegExp | string;
}

const ALL_ROUTES_AND_SETTINGS_TABS: readonly RouteCheck[] = [
  { path: '/', readySelector: '.dashboard-page', expectedText: /TRENDING/i },
  { path: '/discover', readySelector: '.filter-bar', expectedText: /Movies/i },
  { path: '/search', readySelector: 'section h1', expectedText: /Search/i },
  { path: '/downloads', readySelector: '.downloads-container' },
  { path: '/library', readySelector: '.library-page' },
  {
    path: '/calendar',
    readySelector: '.page-header .title',
    expectedText: /Calendar/i,
  },
  {
    path: '/arr/wanted',
    readySelector: '.ops-page',
    expectedText: /Wanted · Missing & Cutoff Unmet/i,
  },
  {
    path: '/arr/queue',
    readySelector: '.ops-page',
    expectedText: /Activity Queue/i,
  },
  {
    path: '/arr/history',
    readySelector: '.ops-page',
    expectedText: /Import & Upgrade History/i,
  },
  {
    path: '/arr/blocklist',
    readySelector: '.ops-page',
    expectedText: /Blocked Releases/i,
  },
  {
    path: '/arr/tasks',
    readySelector: '.ops-page',
    expectedText: /Scheduled Tasks/i,
  },
  {
    path: '/arr/settings',
    readySelector: '.arr-settings-hub',
    expectedText: /Media Profiles, Watchlists & Folders/i,
  },
  {
    path: '/settings?tab=general',
    readySelector: '#settings-tabpanel-general',
    expectedText: /AUTHENTICATION & TRUSTED REVERSE-PROXY SSO/i,
  },
  {
    path: '/settings?tab=accounts',
    readySelector: '#settings-tabpanel-accounts',
  },
  {
    path: '/settings?tab=downloads',
    readySelector: '.settings-viewport',
  },
  {
    path: '/settings?tab=download',
    readySelector: '#settings-tabpanel-download',
  },
  {
    path: '/settings?tab=sources',
    readySelector: '#settings-tabpanel-sources',
    expectedText: /FSHARE CATALOG SOURCES/i,
  },
  {
    path: '/settings?tab=indexers',
    readySelector: '#settings-tabpanel-indexers',
    expectedText: /Public Trackers/i,
  },
  {
    path: '/settings?tab=integrations',
    readySelector: '#settings-tabpanel-integrations',
    expectedText: /Embedded Radarr-lite & Sonarr-lite/i,
  },
  {
    path: '/settings?tab=migration',
    readySelector: '#settings-tabpanel-migration',
    expectedText: /1-CLICK IMPORT FROM LEGACY SONARR \/ RADARR/i,
  },
  {
    path: '/settings?tab=logs',
    readySelector: '#settings-tabpanel-logs',
    expectedText: /SERVER LOGS/i,
  },
];

test.describe('02 · Full Route & Settings Sweep, Cyber-Dark Elite Surfaces & /api/ws Realtime', () => {
  test('navigates every UI route and settings tab with 0 pageerrors, 0 console.errors, 0 HTTP 5xx, dark-only surfaces, and live /api/ws connection', async ({
    page,
    context,
    flasharrServer,
  }) => {
    await bootstrapAuthenticatedContext(flasharrServer, context);
    const diag = attachStrictDiagnostics(page);

    for (const route of ALL_ROUTES_AND_SETTINGS_TABS) {
      const response = await page.goto(`${flasharrServer.baseURL}${route.path}`);
      expect(
        response?.status() ?? 200,
        `Expected non-5xx document response for ${route.path}`,
      ).toBeLessThan(400);

      await waitForAppShellReady(page);
      const target = page.locator(route.readySelector).first();
      await expect(
        target,
        `Expected ${route.readySelector} to be visible on ${route.path}`,
      ).toBeVisible();

      if (route.expectedText) {
        await expect(page.locator('body')).toContainText(route.expectedText);
      }

      // Verify Cyber-Dark Elite dark background and absence of any light theme toggle/mode
      await assertCyberDarkBackground(page, route.path);
      const dataTheme = await page.evaluate(() =>
        document.documentElement.getAttribute('data-theme'),
      );
      expect(dataTheme).not.toBe('light');

      // Verify /api/ws realtime indicator connects cleanly on realtime-instrumented views
      if (route.path === '/arr/queue') {
        await expect(page.locator('.ws-pill.live')).toContainText('WS LIVE', {
          timeout: 10_000,
        });
      }
      if (route.path === '/settings?tab=general') {
        const liveSocket = page.locator('.kv-cell', { hasText: 'LIVE SOCKET' });
        await expect(liveSocket).toContainText('Connected', { timeout: 10_000 });
        await expect(liveSocket).toContainText('/api/ws');
      }

      diag.assertClean(`after visiting ${route.path}`);
    }
  });
});
