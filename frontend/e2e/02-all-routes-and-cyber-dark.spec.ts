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
    expectedText: /Wanted/i,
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
    expectedText: /Authentication & trusted proxy SSO/i,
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
    path: '/settings?tab=integrations',
    readySelector: '#settings-tabpanel-integrations',
    expectedText: /Embedded Radarr-lite & Sonarr-lite/i,
  },
  {
    path: '/settings?tab=migration',
    readySelector: '#settings-tabpanel-migration',
    expectedText: /Connect to Arr Suite/i,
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
    await page.emulateMedia({ reducedMotion: 'reduce' });
    await page.route('**/api/discovery/trending?*', (route) =>
      route.fulfill({
        json: {
          items: [
            {
              tmdb_id: 1,
              title: 'Night Crossing',
              backdrop_path: null,
              poster_path: null,
              vote_average: 7.4,
            },
          ],
          page: 1,
          total_pages: 1,
        },
      }),
    );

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

      if (route.path === '/') {
        const hero = page.locator('.hero-section');
        const slide = hero.locator('.carousel-3d-item.current');
        await expect(hero).toHaveCSS('height', '320px');
        await expect(slide).toHaveCSS('height', '180px');
        await expect(slide).toBeInViewport({ ratio: 1 });
        const schedule = page.getByRole('region', { name: 'Upcoming schedule' });
        await expect(schedule).toBeInViewport({ ratio: 1 });
        const stage = await hero.boundingBox();
        const rail = await schedule.boundingBox();
        expect(rail!.y).toBe(stage!.y);
        expect(rail!.x).toBeGreaterThan(stage!.x + stage!.width);

        const card = await slide.boundingBox();
        expect(Math.round(card!.width)).toBe(Math.round(Math.min(600, stage!.width * 0.76)));
        expect(Math.round(card!.x + card!.width / 2)).toBe(Math.round(stage!.x + stage!.width / 2));
        const wings = hero.locator('.carousel-3d-item:not(.current)[inert]');
        await expect(wings).toHaveCount(2);
        for (const wing of await wings.all()) {
          await expect(wing).toBeInViewport();
          await expect(wing).toHaveCSS('transform', /^matrix3d\(/);
          await expect(wing).toHaveCSS('opacity', '0.66');
        }
        expect((await wings.first().boundingBox())!.x).toBeLessThan(card!.x);
        const rightWing = await wings.last().boundingBox();
        expect(rightWing!.x + rightWing!.width).toBeGreaterThan(card!.x + card!.width);

        // Both feeds share a title. Only the centered artwork can be opened.
        const link = slide.getByRole('link');
        await expect(hero.locator('.carousel-3d-item:not([inert]) a[href]')).toHaveCount(1);
        await expect(link).toHaveAttribute('tabindex', '0');
        await expect(link).toHaveAttribute('href', '/movie/1');
        await hero.getByRole('button', { name: 'Next slide' }).click();
        await expect(link).toHaveAttribute('href', '/tv/1');
        await hero.getByRole('button', { name: 'Previous slide' }).click();
        await expect(link).toHaveAttribute('href', '/movie/1');
        await link.focus();
        for (const [key, destination] of [
          ['ArrowRight', '/tv/1'],
          ['Home', '/movie/1'],
          ['End', '/tv/1'],
          ['ArrowLeft', '/movie/1'],
        ]) {
          await page.keyboard.press(key);
          await expect(link).toHaveAttribute('href', destination);
          await expect(link).toBeFocused();
        }
        const statuses = page.locator('.status-strip > .status-item');
        await expect(statuses).toHaveCount(3);
        await expect(statuses.locator('.status-label')).toHaveText([
          'Library',
          'Account',
          'System health',
        ]);
      }
      if (route.path === '/arr/wanted') {
        await expect(page.getByRole('heading', { level: 1, name: 'Wanted' })).toBeVisible();
        await expect(target.getByRole('tab', { name: /Missing/i })).toBeVisible();
        await expect(target.getByRole('tab', { name: /Cutoff unmet/i })).toBeVisible();
      }

      if (route.path === '/discover') {
        const tabs = page.getByRole('tablist', { name: 'Media type' });
        const movies = tabs.getByRole('tab', { name: 'Movies' });
        await movies.press('ArrowRight');
        await expect(tabs.getByRole('tab', { name: 'TV', selected: true })).toBeFocused();
        const marker = tabs.locator('.u416-th');
        await expect(marker).toBeVisible();
        await expect(marker).toHaveCSS('transition-duration', '0s');
        await page.keyboard.press('Home');
        await expect(movies).toBeFocused();
      }
      if (route.path === '/downloads') {
        const nav = page.locator('#app-navigation');
        const downloads = nav.getByRole('link', { name: 'Downloads' });
        await expect(downloads.locator('svg.lucide')).toHaveCount(1);
        await downloads.press('ArrowUp');
        await expect(nav.getByRole('link', { name: 'Calendar' })).toBeFocused();
        await expect(downloads).toHaveAttribute('aria-current', 'page');
        const toolbar = page.locator('.toolbar');
        await toolbar.getByRole('button', { name: 'Refresh downloads' }).hover();
        await expect(toolbar.getByRole('tooltip')).toHaveText('Refresh downloads');
        await expect(toolbar.getByRole('tooltip')).toHaveCSS('opacity', '1');
        await page.keyboard.press('Escape');
        await expect(toolbar.getByRole('tooltip')).toHaveCount(0);
      }

      // The page canvas stays on surface-0, even when controls use raised surfaces.
      await expect(page.locator('html')).toHaveCSS('--cui-surface-0', '#010203');
      await expect(page.locator('body')).toHaveCSS('background-color', 'rgb(1, 2, 3)');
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
        const liveSocket = page.getByRole('status', { name: 'Live socket', exact: true });
        await expect(liveSocket.getByText('Connected', { exact: true })).toBeVisible({
          timeout: 10_000,
        });
        await expect(liveSocket.getByText('/api/ws', { exact: true })).toBeVisible();
      }

      diag.assertClean(`after visiting ${route.path}`);
    }
  });
});
