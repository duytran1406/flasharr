import type { Page } from '@playwright/test';
import {
  attachStrictDiagnostics,
  bootstrapAuthenticatedContext,
  type BootstrappedSession,
  type EphemeralFlasharrServer,
  expect,
  test,
  waitForAppShellReady,
} from './fixtures';

interface SeededCatalogIds {
  movieTmdbId: number;
  movieFileId: number;
  seriesLibraryId: number;
  epFileId: number;
}

interface ResponsiveRouteTarget {
  path: string;
  readySelector: string;
  afterReady?: (page: Page) => Promise<void>;
}

async function seedPopulatedWorkspace(
  server: EphemeralFlasharrServer,
  session: BootstrappedSession,
): Promise<SeededCatalogIds> {
  const cookieHeader = `${session.sessionCookieName}=${session.sessionCookieValue}`;
  const jsonHeaders = {
    'content-type': 'application/json',
    cookie: cookieHeader,
  };

  // Root folders are already registered by bootstrapAuthenticatedContext(configureLibraryRoots=true)
  const scanRes = await fetch(`${server.baseURL}/api/library/scan`, {
    method: 'POST',
    headers: jsonHeaders,
    body: JSON.stringify({ kind: 'all' }),
  });
  if (!scanRes.ok) {
    throw new Error(`POST /api/library/scan failed (${scanRes.status}): ${await scanRes.text()}`);
  }

  const importRes = await fetch(`${server.baseURL}/api/catalog/sources/import`, {
    method: 'POST',
    headers: jsonHeaders,
    body: JSON.stringify({ use_bundled_default: true }),
  });
  if (!importRes.ok) {
    throw new Error(
      `POST /api/catalog/sources/import failed (${importRes.status}): ${await importRes.text()}`,
    );
  }

  const [moviesJson, seriesJson] = await Promise.all([
    fetch(`${server.baseURL}/api/library/movies`, {
      headers: { cookie: cookieHeader },
    }).then((r) => r.json() as Promise<{ items?: Array<{ tmdb_id: number }> }>),
    fetch(`${server.baseURL}/api/library/series`, {
      headers: { cookie: cookieHeader },
    }).then((r) => r.json() as Promise<{ items?: Array<{ library_id: number }> }>),
  ]);

  const movieTmdbId = moviesJson.items?.[0]?.tmdb_id ?? 0;
  const seriesLibraryId = seriesJson.items?.[0]?.library_id ?? 0;
  expect(movieTmdbId).toBeGreaterThan(0);
  expect(seriesLibraryId).toBeGreaterThan(0);

  const seriesDetail = (await fetch(`${server.baseURL}/api/library/series/${seriesLibraryId}`, {
    headers: { cookie: cookieHeader },
  }).then((r) => r.json())) as {
    episodes?: Array<{ file_id?: number | null }>;
  };
  const epFileId =
    seriesDetail.episodes?.find((ep) => typeof ep.file_id === 'number' && ep.file_id > 0)
      ?.file_id ?? 0;
  expect(epFileId).toBeGreaterThan(0);

  let movieFileId = 0;
  for (const candidateId of [1, 2, 3, 4]) {
    const fRes = await fetch(`${server.baseURL}/api/subtitles/file/${candidateId}`, {
      headers: { cookie: cookieHeader },
    });
    if (fRes.ok) {
      const fJson = (await fRes.json()) as { relative_path?: string };
      if (fJson.relative_path?.includes('Inception')) {
        movieFileId = candidateId;
        break;
      }
    }
  }
  expect(movieFileId).toBeGreaterThan(0);

  return {
    movieTmdbId,
    movieFileId,
    seriesLibraryId,
    epFileId,
  };
}

async function assertZeroHorizontalOverflow(page: Page, contextLabel: string): Promise<void> {
  const metrics = await page.evaluate(() => {
    const describeEl = (el: Element): string => {
      const tag = el.tagName.toLowerCase();
      const id = el.id ? `#${el.id}` : '';
      const cls =
        typeof (el as HTMLElement).className === 'string' && (el as HTMLElement).className.trim()
          ? `.${(el as HTMLElement).className.trim().split(/\s+/).slice(0, 3).join('.')}`
          : '';
      return `${tag}${id}${cls}`;
    };

    const hasHorizontalClipOrScrollAncestor = (el: Element): boolean => {
      let cur = el.parentElement;
      while (cur && cur !== document.body && cur !== document.documentElement) {
        const ox = window.getComputedStyle(cur).overflowX;
        if (ox === 'auto' || ox === 'scroll' || ox === 'hidden' || ox === 'clip') {
          const parentRect = cur.getBoundingClientRect();
          if (parentRect.right <= window.innerWidth + 1.5) {
            return true;
          }
        }
        cur = cur.parentElement;
      }
      return false;
    };

    const innerWidth = window.innerWidth;
    const docScrollWidth = document.documentElement.scrollWidth;
    const viewContainer = document.querySelector<HTMLElement>('.view-container');
    const viewScrollWidth = viewContainer ? viewContainer.scrollWidth : 0;
    const viewClientWidth = viewContainer ? viewContainer.clientWidth : 0;

    const offenders: string[] = [];
    if (
      docScrollWidth > innerWidth + 1 ||
      (viewContainer && viewScrollWidth > viewClientWidth + 1)
    ) {
      for (const el of document.querySelectorAll('*')) {
        const cs = window.getComputedStyle(el);
        if (
          cs.display === 'none' ||
          cs.visibility === 'hidden' ||
          Number.parseFloat(cs.opacity) === 0
        ) {
          continue;
        }
        const rect = el.getBoundingClientRect();
        if (rect.width <= 0 || rect.height <= 0) continue;
        if (rect.right > innerWidth + 1.5 && !hasHorizontalClipOrScrollAncestor(el)) {
          offenders.push(
            `${describeEl(el)} [left=${rect.left.toFixed(1)}, right=${rect.right.toFixed(1)}, width=${rect.width.toFixed(1)}]`,
          );
          if (offenders.length >= 10) break;
        }
      }
    }

    return {
      innerWidth,
      docScrollWidth,
      hasViewContainer: Boolean(viewContainer),
      viewScrollWidth,
      viewClientWidth,
      offenders,
    };
  });

  expect
    .soft(
      metrics.docScrollWidth,
      `Expected documentElement.scrollWidth (${metrics.docScrollWidth}) <= window.innerWidth + 1 (${metrics.innerWidth + 1}) on ${contextLabel}. Offenders: ${metrics.offenders.join('; ')}`,
    )
    .toBeLessThanOrEqual(metrics.innerWidth + 1);

  if (metrics.hasViewContainer) {
    expect
      .soft(
        metrics.viewScrollWidth,
        `Expected .view-container scrollWidth (${metrics.viewScrollWidth}) <= clientWidth + 1 (${metrics.viewClientWidth + 1}) on ${contextLabel}. Offenders: ${metrics.offenders.join('; ')}`,
      )
      .toBeLessThanOrEqual(metrics.viewClientWidth + 1);
  }
}

function buildSeededRoutes(ids: SeededCatalogIds): ResponsiveRouteTarget[] {
  return [
    { path: '/', readySelector: '.dashboard-page' },
    { path: '/downloads', readySelector: '.downloads-container' },
    { path: '/discover', readySelector: '.discover-page' },
    { path: '/search', readySelector: 'section h1' },
    {
      path: '/library',
      readySelector: '.library-page',
      afterReady: async (page) => {
        await expect(page.locator('.media-card', { hasText: 'Severance' }).first()).toBeVisible();
        await page.locator('.filter-bar .media-toggle button', { hasText: /^Movies$/i }).click();
        await expect(page.locator('.media-card', { hasText: 'Inception' }).first()).toBeVisible();
      },
    },
    {
      path: `/movie/${ids.movieTmdbId}?file_id=${ids.movieFileId}`,
      readySelector: 'h1.detail-title',
    },
    {
      path: `/library/series/${ids.seriesLibraryId}`,
      readySelector: '.episode-list',
    },
    { path: '/calendar', readySelector: '.calendar-page' },
    { path: '/arr/wanted', readySelector: '.ops-page' },
    { path: '/arr/queue', readySelector: '.ops-page' },
    { path: '/arr/history', readySelector: '.ops-page' },
    { path: '/arr/blocklist', readySelector: '.ops-page' },
    { path: '/arr/tasks', readySelector: '.ops-page' },
    { path: '/arr/settings', readySelector: '.arr-settings-hub' },
    {
      path: '/settings?tab=general',
      readySelector: '#settings-tabpanel-general',
    },
    {
      path: '/settings?tab=accounts',
      readySelector: '#settings-tabpanel-accounts',
    },
    {
      path: '/settings?tab=download',
      readySelector: '#settings-tabpanel-download',
    },
    {
      path: '/settings?tab=sources',
      readySelector: '#settings-tabpanel-sources',
    },
    {
      path: '/settings?tab=integrations',
      readySelector: '#settings-tabpanel-integrations',
    },
    {
      path: '/settings?tab=migration',
      readySelector: '#settings-tabpanel-migration',
    },
    {
      path: '/settings?tab=logs',
      readySelector: '#settings-tabpanel-logs',
    },
  ];
}

test.describe('04 · Responsive Mobile (390x844, 360x740), Tablet (768x1024) & Live Breakpoint Adaptation', () => {
  test('sweeps all seeded routes at Mobile (390x844) & Compact Mobile (360x740) with zero horizontal overflow and interactive mobile bottom-nav + drawer navigation', async ({
    page,
    context,
    flasharrServer,
  }) => {
    const session = await bootstrapAuthenticatedContext(flasharrServer, context);
    const catalogIds = await seedPopulatedWorkspace(flasharrServer, session);
    const diag = attachStrictDiagnostics(page);
    await page.emulateMedia({ reducedMotion: 'reduce' });
    const allRoutes = buildSeededRoutes(catalogIds);

    // ─────────────────────────────────────────────────────────────────────────
    // 1. Mobile (390x844) Full-Route Sweep with Real Seeded Library & Catalog Data
    // ─────────────────────────────────────────────────────────────────────────
    await page.setViewportSize({ width: 390, height: 844 });

    for (const route of allRoutes) {
      const res = await page.goto(`${flasharrServer.baseURL}${route.path}`);
      expect(res?.status() ?? 200).toBeLessThan(400);
      await waitForAppShellReady(page);
      await expect(page.locator(route.readySelector).first()).toBeVisible();

      if (route.afterReady) {
        await route.afterReady(page);
      }

      await assertZeroHorizontalOverflow(page, `390x844 ${route.path}`);
      diag.assertClean(`390x844 after ${route.path}`);
    }

    // ─────────────────────────────────────────────────────────────────────────
    // 2. Interactive Mobile Navigation (Header, Bottom Bar & Slide-Out Drawer) on 390x844
    // ─────────────────────────────────────────────────────────────────────────
    await page.goto(`${flasharrServer.baseURL}/`);
    await waitForAppShellReady(page);

    const mobileHeader = page.locator('header.mobile-header');
    const desktopHeader = page.locator('header.desktop-header');
    const mobileBottomNav = page.locator('nav.mobile-bottom-nav');

    await expect(mobileHeader).toBeVisible();
    await expect(desktopHeader).toBeHidden();
    await expect(mobileBottomNav).toBeVisible();

    // Verify mobile chrome fits completely within [0, 390] without horizontal clipping
    const mobileChromeBounds = await page.evaluate(() => {
      const hdr = document.querySelector('header.mobile-header')!.getBoundingClientRect();
      const nav = document.querySelector('nav.mobile-bottom-nav')!.getBoundingClientRect();
      const tabs = [...document.querySelectorAll('nav.mobile-bottom-nav .mobile-nav-tab')].map(
        (t) => {
          const r = t.getBoundingClientRect();
          return { left: r.left, right: r.right, width: r.width, height: r.height };
        },
      );
      return {
        header: { left: hdr.left, right: hdr.right },
        bottomNav: { left: nav.left, right: nav.right },
        tabs,
      };
    });
    expect(mobileChromeBounds.header.left).toBeGreaterThanOrEqual(-1);
    expect(mobileChromeBounds.header.right).toBeLessThanOrEqual(391);
    expect(mobileChromeBounds.bottomNav.left).toBeGreaterThanOrEqual(-1);
    expect(mobileChromeBounds.bottomNav.right).toBeLessThanOrEqual(391);
    expect(mobileChromeBounds.tabs).toHaveLength(5);
    for (const tabRect of mobileChromeBounds.tabs) {
      expect(tabRect.left).toBeGreaterThanOrEqual(-1);
      expect(tabRect.right).toBeLessThanOrEqual(391);
      expect(tabRect.height).toBeGreaterThanOrEqual(44);
    }

    // Navigate across bottom nav tabs via click/tap
    await mobileBottomNav.getByRole('link', { name: 'Discover' }).click();
    await expect(page).toHaveURL(/\/discover$/);
    await expect(page.locator('.discover-page')).toBeVisible();
    await expect(mobileBottomNav.getByRole('link', { name: 'Discover' })).toHaveAttribute(
      'aria-current',
      'page',
    );
    await assertZeroHorizontalOverflow(page, '390x844 bottom-nav -> /discover');

    const filterBar = page.locator('.filter-bar');
    const filters = filterBar.getByRole('button', { name: 'Filters', exact: true });
    const genre = filterBar.getByRole('button', { name: 'Genre', exact: true });
    await expect(filterBar.locator('#filter-search')).toBeVisible();
    await expect(filters).toHaveAttribute('aria-expanded', 'false');
    await filters.click();
    await genre.click();
    await expect(page.locator('dialog.genre-sheet')).toBeVisible();
    await page.keyboard.press('Escape');
    await expect(genre).toBeFocused();
    await filters.click();
    await expect(genre).toBeHidden();

    await mobileBottomNav.getByRole('link', { name: 'Downloads' }).click();
    await expect(page).toHaveURL(/\/downloads$/);
    await expect(page.locator('.downloads-container')).toBeVisible();
    await assertZeroHorizontalOverflow(page, '390x844 bottom-nav -> /downloads');

    await mobileBottomNav.getByRole('link', { name: 'Library' }).click();
    await expect(page).toHaveURL(/\/library$/);
    await expect(page.locator('.library-page')).toBeVisible();
    await assertZeroHorizontalOverflow(page, '390x844 bottom-nav -> /library');

    // Open mobile navigation drawer from header hamburger button and dismiss via Escape
    await mobileHeader.getByRole('button', { name: 'Open navigation menu' }).click();
    const mobileDrawer = page.locator('nav.glass-sidebar.show');
    await expect(mobileDrawer).toBeVisible();
    await expect(mobileDrawer).toHaveAttribute('role', 'dialog');
    await expect(mobileDrawer).toHaveAttribute('aria-modal', 'true');

    await expect
      .poll(async () => (await mobileDrawer.boundingBox())?.x ?? -999)
      .toBeGreaterThanOrEqual(-1);
    const drawerRect = await mobileDrawer.boundingBox();
    expect(drawerRect).not.toBeNull();
    expect(drawerRect!.x).toBeGreaterThanOrEqual(-1);
    expect(drawerRect!.x + drawerRect!.width).toBeLessThanOrEqual(390);

    await page.keyboard.press('Escape');
    await expect(mobileDrawer).toHaveCount(0);
    await expect(page.locator('.mobile-drawer-overlay.active')).toHaveCount(0);

    // Open mobile drawer from bottom-nav "More" button and navigate to /arr/wanted, /calendar, and /settings
    await mobileBottomNav.getByRole('button', { name: 'Open more navigation' }).click();
    await expect(mobileDrawer).toBeVisible();
    await mobileDrawer.getByRole('link', { name: 'Library Ops' }).click();
    await expect(page).toHaveURL(/\/arr\/wanted$/);
    await expect(mobileDrawer).toHaveCount(0);
    await expect(page.locator('.ops-page')).toBeVisible();
    await assertZeroHorizontalOverflow(page, '390x844 drawer -> /arr/wanted');

    await mobileHeader.getByRole('button', { name: 'Open navigation menu' }).click();
    await expect(mobileDrawer).toBeVisible();
    await mobileDrawer.getByRole('link', { name: 'Settings' }).click();
    await expect(page).toHaveURL(/\/settings$/);
    await expect(mobileDrawer).toHaveCount(0);
    await expect(page.locator('#settings-tabpanel-general')).toBeVisible();
    await assertZeroHorizontalOverflow(page, '390x844 drawer -> /settings');

    // ─────────────────────────────────────────────────────────────────────────
    // 3. Compact Mobile (360x740) Full-Route Sweep
    // ─────────────────────────────────────────────────────────────────────────
    await page.setViewportSize({ width: 360, height: 740 });

    const compactRoutes: ResponsiveRouteTarget[] = [
      { path: '/', readySelector: '.dashboard-page' },
      { path: '/downloads', readySelector: '.downloads-container' },
      { path: '/discover', readySelector: '.discover-page' },
      { path: '/search', readySelector: 'section h1' },
      { path: '/library', readySelector: '.library-page' },
      {
        path: `/movie/${catalogIds.movieTmdbId}?file_id=${catalogIds.movieFileId}`,
        readySelector: 'h1.detail-title',
      },
      {
        path: `/library/series/${catalogIds.seriesLibraryId}`,
        readySelector: '.episode-list',
      },
      { path: '/calendar', readySelector: '.calendar-page' },
      { path: '/arr/wanted', readySelector: '.ops-page' },
      { path: '/arr/tasks', readySelector: '.ops-page' },
      { path: '/arr/settings', readySelector: '.arr-settings-hub' },
      {
        path: '/settings?tab=general',
        readySelector: '#settings-tabpanel-general',
      },
      {
        path: '/settings?tab=sources',
        readySelector: '#settings-tabpanel-sources',
      },
      {
        path: '/settings?tab=migration',
        readySelector: '#settings-tabpanel-migration',
      },
      {
        path: '/settings?tab=logs',
        readySelector: '#settings-tabpanel-logs',
      },
    ];

    for (const route of compactRoutes) {
      const res = await page.goto(`${flasharrServer.baseURL}${route.path}`);
      expect(res?.status() ?? 200).toBeLessThan(400);
      await waitForAppShellReady(page);
      await expect(page.locator(route.readySelector).first()).toBeVisible();
      await assertZeroHorizontalOverflow(page, `360x740 ${route.path}`);
      diag.assertClean(`360x740 after ${route.path}`);
    }
  });

  test('adapts cleanly at Tablet (768x1024) and across live breakpoint resizes (1440x900 -> 768x1024 -> 390x844 -> 1440x900) without JS errors, broken WebSocket state, or stuck overlays', async ({
    page,
    context,
    flasharrServer,
  }) => {
    const session = await bootstrapAuthenticatedContext(flasharrServer, context);
    const catalogIds = await seedPopulatedWorkspace(flasharrServer, session);
    const diag = attachStrictDiagnostics(page);
    await page.emulateMedia({ reducedMotion: 'reduce' });

    // ─────────────────────────────────────────────────────────────────────────
    // 1. Tablet Portrait (768x1024) Route Sweep
    // ─────────────────────────────────────────────────────────────────────────
    await page.setViewportSize({ width: 768, height: 1024 });

    const tabletRoutes: ResponsiveRouteTarget[] = [
      { path: '/', readySelector: '.dashboard-page' },
      { path: '/downloads', readySelector: '.downloads-container' },
      { path: '/discover', readySelector: '.discover-page' },
      { path: '/library', readySelector: '.library-page' },
      {
        path: `/library/series/${catalogIds.seriesLibraryId}`,
        readySelector: '.episode-list',
      },
      { path: '/calendar', readySelector: '.calendar-page' },
      { path: '/arr/wanted', readySelector: '.ops-page' },
      { path: '/arr/queue', readySelector: '.ops-page' },
      { path: '/arr/tasks', readySelector: '.ops-page' },
      { path: '/arr/settings', readySelector: '.arr-settings-hub' },
      {
        path: '/settings?tab=general',
        readySelector: '#settings-tabpanel-general',
      },
      {
        path: '/settings?tab=migration',
        readySelector: '#settings-tabpanel-migration',
      },
      {
        path: '/settings?tab=logs',
        readySelector: '#settings-tabpanel-logs',
      },
    ];

    for (const route of tabletRoutes) {
      const res = await page.goto(`${flasharrServer.baseURL}${route.path}`);
      expect(res?.status() ?? 200).toBeLessThan(400);
      await waitForAppShellReady(page);
      await expect(page.locator(route.readySelector).first()).toBeVisible();

      // At 768x1024, desktop/tablet sidebar rail & header are active while mobile bottom nav is hidden
      await expect(page.locator('nav.glass-sidebar')).toBeVisible();
      await expect(page.locator('header.desktop-header')).toBeVisible();
      await expect(page.locator('nav.mobile-bottom-nav')).toBeHidden();

      await assertZeroHorizontalOverflow(page, `768x1024 ${route.path}`);
      diag.assertClean(`768x1024 after ${route.path}`);
    }

    // ─────────────────────────────────────────────────────────────────────────
    // 2. Live Breakpoint Resize (1440x900 -> 768x1024 -> 390x844 -> 1440x900)
    //    Verifies WebSocket (/api/ws) continuity and automatic drawer/overlay cleanup
    // ─────────────────────────────────────────────────────────────────────────
    await page.setViewportSize({ width: 1440, height: 900 });
    await page.goto(`${flasharrServer.baseURL}/settings?tab=general`);
    await waitForAppShellReady(page);
    await expect(page.locator('#settings-tabpanel-general')).toBeVisible();
    await expect(page.locator('.kv-cell', { hasText: 'LIVE SOCKET' })).toContainText('Connected', {
      timeout: 10_000,
    });
    await assertZeroHorizontalOverflow(page, 'live-resize 1440x900 /settings?tab=general');

    // 1440x900 -> 768x1024 (Tablet)
    await page.setViewportSize({ width: 768, height: 1024 });
    await expect(page.locator('header.desktop-header')).toBeVisible();
    await expect(page.locator('nav.mobile-bottom-nav')).toBeHidden();
    await expect(page.locator('.kv-cell', { hasText: 'LIVE SOCKET' })).toContainText('Connected');
    await assertZeroHorizontalOverflow(page, 'live-resize 768x1024 /settings?tab=general');

    // 768x1024 -> 390x844 (Mobile) — open mobile drawer so we test stuck-overlay cleanup on desktop resize!
    await page.setViewportSize({ width: 390, height: 844 });
    await expect(page.locator('header.mobile-header')).toBeVisible();
    await expect(page.locator('nav.mobile-bottom-nav')).toBeVisible();
    await expect(page.locator('.kv-cell', { hasText: 'LIVE SOCKET' })).toContainText('Connected');
    await assertZeroHorizontalOverflow(page, 'live-resize 390x844 /settings?tab=general');

    await page
      .locator('header.mobile-header')
      .getByRole('button', { name: 'Open navigation menu' })
      .click();
    await expect(page.locator('nav.glass-sidebar.show')).toBeVisible();
    await expect(page.locator('.mobile-drawer-overlay.active')).toBeVisible();

    // 390x844 -> 1440x900 while drawer was open: matchMedia listener must auto-close drawer & clear inert!
    await page.setViewportSize({ width: 1440, height: 900 });
    await expect(page.locator('nav.glass-sidebar.show')).toHaveCount(0);
    await expect(page.locator('.mobile-drawer-overlay.active')).toHaveCount(0);
    await expect(page.locator('header.desktop-header')).toBeVisible();
    await expect(page.locator('nav.mobile-bottom-nav')).toBeHidden();

    const mainInertAfterResize = await page
      .locator('main.main-viewport')
      .evaluate((el) => el.hasAttribute('inert'));
    expect(mainInertAfterResize).toBe(false);
    await expect(page.locator('.kv-cell', { hasText: 'LIVE SOCKET' })).toContainText('Connected');
    await assertZeroHorizontalOverflow(page, 'live-resize back to 1440x900 /settings?tab=general');

    // Repeat live breakpoint cycle on /arr/queue (verifying live WS pill) & /library (seeded cards)
    await page.goto(`${flasharrServer.baseURL}/arr/queue`);
    await waitForAppShellReady(page);
    await expect(page.locator('.ws-pill.live')).toContainText('WS LIVE', {
      timeout: 10_000,
    });

    for (const vp of [
      { width: 768, height: 1024 },
      { width: 390, height: 844 },
      { width: 1440, height: 900 },
    ]) {
      await page.setViewportSize(vp);
      await expect(page.locator('.ws-pill.live')).toContainText('WS LIVE');
      await assertZeroHorizontalOverflow(page, `live-resize ${vp.width}x${vp.height} /arr/queue`);
    }

    diag.assertClean('04-tablet-and-live-breakpoint-resize');
  });
});
