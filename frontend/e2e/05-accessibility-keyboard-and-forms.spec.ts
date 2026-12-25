import type { Page } from '@playwright/test';
import {
  attachStrictDiagnostics,
  bootstrapAuthenticatedContext,
  type BootstrappedSession,
  E2E_ADMIN_PASSWORD,
  E2E_ADMIN_USERNAME,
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

interface A11yRouteTarget {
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

  const seriesDetail = (await fetch(`${server.baseURL}/api/library/series/${seriesLibraryId}`, {
    headers: { cookie: cookieHeader },
  }).then((r) => r.json())) as {
    episodes?: Array<{ file_id?: number | null }>;
  };
  const epFileId =
    seriesDetail.episodes?.find((ep) => typeof ep.file_id === 'number' && ep.file_id > 0)
      ?.file_id ?? 0;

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

  return {
    movieTmdbId,
    movieFileId,
    seriesLibraryId,
    epFileId,
  };
}

interface RouteA11yAuditResult {
  htmlLang: string;
  hasMainLandmark: boolean;
  hasNavLandmark: boolean;
  duplicateIds: string[];
  namelessControls: string[];
  contrastFailures: string[];
  checkedControlsCount: number;
  checkedContrastCount: number;
}

async function runDomAccessibilityAndContrastAudit(
  page: Page,
  options: { requireNavLandmark?: boolean } = {},
): Promise<RouteA11yAuditResult> {
  const requireNav = options.requireNavLandmark ?? true;

  const result = await page.evaluate(() => {
    const describeEl = (el: Element): string => {
      const tag = el.tagName.toLowerCase();
      const id = el.id ? `#${el.id}` : '';
      const cls =
        typeof (el as HTMLElement).className === 'string' && (el as HTMLElement).className.trim()
          ? `.${(el as HTMLElement).className.trim().split(/\s+/).slice(0, 3).join('.')}`
          : '';
      const snippet = el.outerHTML.replace(/\s+/g, ' ').slice(0, 140);
      return `${tag}${id}${cls} (${snippet})`;
    };

    const isHiddenOrInert = (el: Element): boolean => {
      if (el.closest('[inert], [aria-hidden="true"]')) return true;
      let cur: Element | null = el;
      while (cur) {
        const cs = window.getComputedStyle(cur);
        if (cs.display === 'none' || cs.visibility === 'hidden') {
          return true;
        }
        cur = cur.parentElement;
      }
      const rect = el.getBoundingClientRect();
      return rect.width <= 0 || rect.height <= 0;
    };

    const extractReadableTextWithoutIconLigatures = (root: Element): string => {
      const parts: string[] = [];
      const walk = (node: Node) => {
        if (node.nodeType === Node.TEXT_NODE) {
          const val = node.textContent?.trim();
          if (val) parts.push(val);
          return;
        }
        if (node.nodeType !== Node.ELEMENT_NODE) return;
        const el = node as Element;
        if (el.getAttribute('aria-hidden') === 'true') return;
        const cs = window.getComputedStyle(el);
        if (cs.display === 'none' || cs.visibility === 'hidden') return;
        if (
          el.classList.contains('material-icons') ||
          el.classList.contains('material-symbols-outlined')
        ) {
          return;
        }
        if (el.tagName === 'IMG') {
          const alt = el.getAttribute('alt')?.trim();
          if (alt) parts.push(alt);
          return;
        }
        if (el.tagName === 'SVG') {
          const svgLabel =
            el.getAttribute('aria-label')?.trim() || el.querySelector('title')?.textContent?.trim();
          if (svgLabel) parts.push(svgLabel);
          return;
        }
        for (const child of el.childNodes) {
          walk(child);
        }
      };
      walk(root);
      return parts.join(' ').replace(/\s+/g, ' ').trim();
    };

    const computeAccessibleName = (el: Element): string => {
      const labelledBy = el.getAttribute('aria-labelledby')?.trim();
      if (labelledBy) {
        const text = labelledBy
          .split(/\s+/)
          .map((id) => {
            const target = document.getElementById(id);
            return target
              ? extractReadableTextWithoutIconLigatures(target) || target.textContent?.trim() || ''
              : '';
          })
          .filter(Boolean)
          .join(' ')
          .trim();
        if (text) return text;
      }

      const ariaLabel = el.getAttribute('aria-label')?.trim();
      if (ariaLabel) return ariaLabel;

      const tag = el.tagName.toLowerCase();
      if (tag === 'input' || tag === 'select' || tag === 'textarea') {
        const formEl = el as HTMLInputElement | HTMLSelectElement | HTMLTextAreaElement;
        if (formEl.labels && formEl.labels.length > 0) {
          const labelText = [...formEl.labels]
            .map((lbl) => extractReadableTextWithoutIconLigatures(lbl))
            .filter(Boolean)
            .join(' ')
            .trim();
          if (labelText) return labelText;
        }
        const wrappingLabel = el.closest('label');
        if (wrappingLabel) {
          const wrapText = extractReadableTextWithoutIconLigatures(wrappingLabel);
          if (wrapText) return wrapText;
        }
        if (
          tag === 'input' &&
          ['submit', 'button', 'reset'].includes((el as HTMLInputElement).type.toLowerCase())
        ) {
          const val = (el as HTMLInputElement).value?.trim();
          if (val) return val;
        }
        const title = el.getAttribute('title')?.trim();
        if (title) return title;
        const placeholder = el.getAttribute('placeholder')?.trim();
        if (placeholder) return placeholder;
        return '';
      }

      // <button> or <a href>
      const innerReadable = extractReadableTextWithoutIconLigatures(el);
      if (innerReadable) return innerReadable;

      const title = el.getAttribute('title')?.trim();
      if (title) return title;

      return '';
    };

    // 1. <html lang> & Landmarks
    const htmlLang = document.documentElement.getAttribute('lang')?.trim() ?? '';
    const hasMainLandmark = [...document.querySelectorAll('main, [role="main"]')].some(
      (el) => !isHiddenOrInert(el),
    );
    const hasNavLandmark = [...document.querySelectorAll('nav, [role="navigation"]')].some((el) => {
      const cs = window.getComputedStyle(el);
      return cs.display !== 'none' && cs.visibility !== 'hidden';
    });

    // 2. Duplicate [id] audit across live DOM
    const idCounts = new Map<string, number>();
    for (const el of document.querySelectorAll('[id]')) {
      const id = el.getAttribute('id') ?? '';
      if (!id.trim()) continue;
      idCounts.set(id, (idCounts.get(id) ?? 0) + 1);
    }
    const duplicateIds = [...idCounts.entries()]
      .filter(([, count]) => count > 1)
      .map(([id, count]) => `#${id} (${count}x)`);

    // 3. Accessible name audit on visible buttons, links, and form controls
    const namelessControls: string[] = [];
    let checkedControlsCount = 0;
    const interactiveSelector = 'button, a[href], input:not([type="hidden"]), select, textarea';
    for (const el of document.querySelectorAll(interactiveSelector)) {
      if (isHiddenOrInert(el)) continue;
      checkedControlsCount++;
      const accName = computeAccessibleName(el);
      if (!accName) {
        namelessControls.push(describeEl(el));
      }
    }

    // 4. WCAG 2.1 Relative Luminance & Contrast Audit on h1/h2 and primary buttons
    type Rgba = [number, number, number, number];

    const parseRgba = (raw: string): Rgba | null => {
      const m = raw.match(
        /rgba?\(\s*([\d.]+)[,\s]+([\d.]+)[,\s]+([\d.]+)(?:[,/\s]+([\d.]+))?\s*\)/i,
      );
      if (!m) return null;
      return [
        Number.parseFloat(m[1]),
        Number.parseFloat(m[2]),
        Number.parseFloat(m[3]),
        m[4] !== undefined ? Number.parseFloat(m[4]) : 1,
      ];
    };

    const parseAllRgbaStops = (bgImage: string): Rgba | null => {
      if (!bgImage || bgImage === 'none') return null;
      const regex = /rgba?\(\s*([\d.]+)[,\s]+([\d.]+)[,\s]+([\d.]+)(?:[,/\s]+([\d.]+))?\s*\)/gi;
      const matches = [...bgImage.matchAll(regex)];
      if (matches.length === 0) return null;
      let r = 0;
      let g = 0;
      let b = 0;
      let a = 0;
      for (const m of matches) {
        r += Number.parseFloat(m[1]);
        g += Number.parseFloat(m[2]);
        b += Number.parseFloat(m[3]);
        a += m[4] !== undefined ? Number.parseFloat(m[4]) : 1;
      }
      const n = matches.length;
      return [r / n, g / n, b / n, a / n];
    };

    const blendOver = (fg: Rgba, bg: [number, number, number]): [number, number, number] => {
      const alpha = Math.max(0, Math.min(1, fg[3]));
      return [
        fg[0] * alpha + bg[0] * (1 - alpha),
        fg[1] * alpha + bg[1] * (1 - alpha),
        fg[2] * alpha + bg[2] * (1 - alpha),
      ];
    };

    const relativeLuminance = ([r, g, b]: [number, number, number]): number => {
      const chan = (v: number): number => {
        const s = Math.max(0, Math.min(255, v)) / 255;
        return s <= 0.03928 ? s / 12.92 : Math.pow((s + 0.055) / 1.055, 2.4);
      };
      return 0.2126 * chan(r) + 0.7152 * chan(g) + 0.0722 * chan(b);
    };

    const contrastRatio = (c1: [number, number, number], c2: [number, number, number]): number => {
      const l1 = relativeLuminance(c1);
      const l2 = relativeLuminance(c2);
      const lighter = Math.max(l1, l2);
      const darker = Math.min(l1, l2);
      return (lighter + 0.05) / (darker + 0.05);
    };

    const computeEffectiveBackground = (el: Element): [number, number, number] => {
      const layers: Rgba[] = [];
      let cur: Element | null = el;
      while (cur) {
        const cs = window.getComputedStyle(cur);
        const bgClip = cs.getPropertyValue('-webkit-background-clip') || cs.backgroundClip;
        if (bgClip !== 'text') {
          const grad = parseAllRgbaStops(cs.backgroundImage);
          if (grad && grad[3] > 0) {
            layers.push(grad);
          }
          const bg = parseRgba(cs.backgroundColor);
          if (bg && bg[3] > 0) {
            layers.push(bg);
          }
        }
        cur = cur.parentElement;
      }
      // Base Obsidian surface-0 (#010203)
      let base: [number, number, number] = [1, 2, 3];
      for (let i = layers.length - 1; i >= 0; i--) {
        base = blendOver(layers[i], base);
      }
      return base;
    };

    const computeCumulativeOpacity = (el: Element): number => {
      let op = 1;
      let cur: Element | null = el;
      while (cur) {
        const parsed = Number.parseFloat(window.getComputedStyle(cur).opacity);
        if (Number.isFinite(parsed)) op *= parsed;
        cur = cur.parentElement;
      }
      return Math.max(0, Math.min(1, op));
    };

    const contrastFailures: string[] = [];
    let checkedContrastCount = 0;
    const contrastTargets = document.querySelectorAll(
      'h1, h2, button[type="submit"]:not(:disabled), ' +
        ':is(.flasharr-btn--primary, .flasharr-btn--flash, .cui-button[data-variant="primary"]):not(:disabled):not([aria-disabled="true"])',
    );

    for (const el of contrastTargets) {
      if (isHiddenOrInert(el)) continue;
      const text = extractReadableTextWithoutIconLigatures(el);
      if (!text) continue;

      // Measure actual label element inside .flasharr-btn if present
      const textNodeHost = el.querySelector('.btn-label') ?? el;
      const cs = window.getComputedStyle(textNodeHost);
      const bgClip = cs.getPropertyValue('-webkit-background-clip') || cs.backgroundClip;
      let rawFg = parseRgba(cs.color);
      if (bgClip === 'text') {
        rawFg = parseAllRgbaStops(cs.backgroundImage) ?? rawFg;
      }
      if (!rawFg) continue;

      const opacity = computeCumulativeOpacity(textNodeHost);
      // Mid-animation guard: skip elements currently fading in (< 0.5 opacity from route transition)
      if (opacity < 0.5) continue;

      const bg = computeEffectiveBackground(el);
      const effectiveFg = blendOver([rawFg[0], rawFg[1], rawFg[2], rawFg[3] * opacity], bg);
      const ratio = contrastRatio(effectiveFg, bg);

      const fontSizePx = Number.parseFloat(cs.fontSize) || 16;
      const fontWeight = Number.parseInt(cs.fontWeight, 10) || 400;
      // WCAG 1.4.3 uses rendered size, not heading rank.
      const isLargeText = fontSizePx >= 24 || (fontSizePx >= 18.67 && fontWeight >= 700);
      const minRequired = isLargeText ? 3.0 : 4.5;

      checkedContrastCount++;
      if (ratio < minRequired) {
        contrastFailures.push(
          `${describeEl(el)} "${text.slice(0, 40)}" ratio=${ratio.toFixed(2)} < ${minRequired} (fg=rgb(${effectiveFg.map((n) => Math.round(n)).join(',')}), bg=rgb(${bg.map((n) => Math.round(n)).join(',')}), size=${fontSizePx}px/${fontWeight})`,
        );
      }
    }

    return {
      htmlLang,
      hasMainLandmark,
      hasNavLandmark,
      duplicateIds,
      namelessControls,
      contrastFailures,
      checkedControlsCount,
      checkedContrastCount,
    };
  });

  expect(result.htmlLang.length).toBeGreaterThan(0);
  expect(result.hasMainLandmark).toBe(true);
  if (requireNav) {
    expect(result.hasNavLandmark).toBe(true);
  }
  return result;
}

test.describe('05 · WCAG Accessibility, Semantic Landmarks, Keyboard Navigation, Modals & Form UX', () => {
  test('audits <html lang>, landmarks, zero duplicate IDs, accessible names on all visible controls, and WCAG contrast across primary routes', async ({
    page,
    context,
    flasharrServer,
  }) => {
    const session = await bootstrapAuthenticatedContext(flasharrServer, context);
    const ids = await seedPopulatedWorkspace(flasharrServer, session);
    const diag = attachStrictDiagnostics(page);

    // Disable transitions/animations via reduced-motion so route fade-ins settle instantaneously for contrast measurement
    await page.emulateMedia({ reducedMotion: 'reduce' });

    const primaryRoutes: A11yRouteTarget[] = [
      { path: '/', readySelector: '.dashboard-page' },
      { path: '/discover', readySelector: '.discover-page' },
      { path: '/downloads', readySelector: '.downloads-container' },
      {
        path: '/library',
        readySelector: '.library-page',
        afterReady: async (p) => {
          await expect(p.locator('.media-card', { hasText: 'Severance' }).first()).toBeVisible();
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

    for (const route of primaryRoutes) {
      await page.goto(`${flasharrServer.baseURL}${route.path}`);
      await waitForAppShellReady(page);
      await expect(page.locator(route.readySelector).first()).toBeVisible();
      if (route.afterReady) {
        await route.afterReady(page);
      }

      const audit = await runDomAccessibilityAndContrastAudit(page);
      expect
        .soft(audit.duplicateIds, `Expected 0 duplicate [id] attributes on ${route.path}`)
        .toEqual([]);
      expect
        .soft(
          audit.namelessControls,
          `Expected every visible button, link, and form control to have a non-empty accessible name on ${route.path}`,
        )
        .toEqual([]);
      expect
        .soft(
          audit.contrastFailures,
          `Expected all visible h1/h2 headings and primary buttons to meet WCAG contrast on ${route.path}`,
        )
        .toEqual([]);
      expect.soft(audit.checkedControlsCount).toBeGreaterThan(0);
      expect
        .soft(audit.checkedContrastCount, `No contrast targets on ${route.path}`)
        .toBeGreaterThan(0);

      diag.assertClean(`05-a11y after ${route.path}`);
    }
  });

  test('verifies Tab/Shift+Tab focus indicators, modal Escape dismissal & focus trap, form validation errors, and keyboard logout + Enter sign-in', async ({
    page,
    context,
    flasharrServer,
  }) => {
    const session = await bootstrapAuthenticatedContext(flasharrServer, context);
    const ids = await seedPopulatedWorkspace(flasharrServer, session);
    const diag = attachStrictDiagnostics(page);

    await page.emulateMedia({ reducedMotion: 'reduce' });

    // ─────────────────────────────────────────────────────────────────────────
    // 1. Keyboard Tab / Shift+Tab Traversal & Visible Focus Rings
    // ─────────────────────────────────────────────────────────────────────────
    await page.goto(`${flasharrServer.baseURL}/`);
    await waitForAppShellReady(page);
    await expect(page.locator('.dashboard-page')).toBeVisible();

    const visitedControls: string[] = [];
    for (let step = 0; step < 8; step++) {
      await page.keyboard.press('Tab');
      const focusInfo = await page.evaluate(() => {
        const el = document.activeElement;
        if (!el || el === document.body) return null;
        const cs = window.getComputedStyle(el);
        const parentFocusBox = el.parentElement
          ? window.getComputedStyle(el.parentElement).boxShadow
          : 'none';
        const hasOutline = cs.outlineStyle !== 'none' && Number.parseFloat(cs.outlineWidth) > 0;
        const hasBoxShadow = cs.boxShadow !== 'none' || parentFocusBox !== 'none';
        return {
          key: `${el.tagName.toLowerCase()}:${el.getAttribute('aria-label') || el.getAttribute('href') || el.textContent?.trim().slice(0, 24) || ''}`,
          tag: el.tagName.toLowerCase(),
          hasVisibleFocus: hasOutline || hasBoxShadow,
          outlineStyle: cs.outlineStyle,
          outlineWidth: cs.outlineWidth,
          boxShadow: cs.boxShadow,
        };
      });

      expect(focusInfo, `Expected focused element on Tab step ${step + 1}`).not.toBeNull();
      expect(
        focusInfo!.hasVisibleFocus,
        `Expected visible focus indicator on ${focusInfo!.key} (outline=${focusInfo!.outlineStyle}/${focusInfo!.outlineWidth}, boxShadow=${focusInfo!.boxShadow})`,
      ).toBe(true);
      visitedControls.push(focusInfo!.key);
    }

    // Ensure Tab moved across distinct controls rather than getting stuck
    expect(new Set(visitedControls).size).toBeGreaterThanOrEqual(6);

    // Verify Shift+Tab moves focus backward to the immediately preceding control
    const beforeShiftTab = visitedControls[visitedControls.length - 2];
    await page.keyboard.press('Shift+Tab');
    const afterShiftTabKey = await page.evaluate(() => {
      const el = document.activeElement;
      if (!el) return '';
      return `${el.tagName.toLowerCase()}:${el.getAttribute('aria-label') || el.getAttribute('href') || el.textContent?.trim().slice(0, 24) || ''}`;
    });
    expect(afterShiftTabKey).toBe(beforeShiftTab);

    // ─────────────────────────────────────────────────────────────────────────
    // 2. Modal Keyboard Opening, Focus Trap & Escape Dismissal
    // ─────────────────────────────────────────────────────────────────────────
    await page.goto(`${flasharrServer.baseURL}/library/series/${ids.seriesLibraryId}`);
    await waitForAppShellReady(page);
    await expect(page.locator('.episode-row').first()).toBeVisible();

    const subTriggerBtn = page
      .locator('.episode-row')
      .first()
      .getByRole('button', { name: /Subtitles \(VI\/EN\)/i });
    await subTriggerBtn.focus();
    await page.keyboard.press('Enter');

    const subModal = page.getByRole('dialog', {
      name: /Subtitles manager for Severance/i,
    });
    await expect(subModal).toBeVisible();
    await expect(subModal).toHaveAttribute('aria-modal', 'true');

    // Audit the open SubtitleModal for accessible names and contrast
    const modalAudit = await runDomAccessibilityAndContrastAudit(page);
    expect(modalAudit.namelessControls).toEqual([]);
    expect(modalAudit.duplicateIds).toEqual([]);

    // Tab inside modal stays trapped inside [role="dialog"]
    for (let i = 0; i < 6; i++) {
      await page.keyboard.press('Tab');
      const insideDialog = await subModal.evaluate((dlg) => dlg.contains(document.activeElement));
      expect(insideDialog).toBe(true);
    }

    // Escape dismisses SubtitleModal cleanly and restores focus to trigger button
    await page.keyboard.press('Escape');
    await expect(subModal).toHaveCount(0);
    const returnedToSubTrigger = await subTriggerBtn.evaluate(
      (btn) => document.activeElement === btn,
    );
    expect(returnedToSubTrigger).toBe(true);

    // Also verify Ctrl+n opens Add Download modal and Escape dismisses it
    await page.keyboard.press('Control+n');
    const addDownloadDialog = page.getByRole('dialog', {
      name: 'Add Download',
    });
    await expect(addDownloadDialog).toBeVisible();
    await page.keyboard.press('Escape');
    await expect(addDownloadDialog).toHaveCount(0);

    // ─────────────────────────────────────────────────────────────────────────
    // 3. Interactive Form Validation & User-Readable Error Feedback
    // ─────────────────────────────────────────────────────────────────────────
    // 3a. Submitting an unsupported link scheme in unified Add Download modal
    await page.goto(`${flasharrServer.baseURL}/downloads`);
    await waitForAppShellReady(page);
    await page
      .locator('header.desktop-header')
      .getByRole('button', { name: /Add Download/i })
      .click();
    await expect(addDownloadDialog).toBeVisible();

    // First: unsupported scheme rejected cleanly by client form validation with zero network noise
    await addDownloadDialog
      .locator('#intake-links-textarea')
      .fill('ftp://unsupported.invalid/nonexistent-video.mkv');
    await addDownloadDialog.getByRole('button', { name: /Queue Download/i }).click();

    const urlErrorBanner = addDownloadDialog.locator('.error-message[role="alert"]');
    await expect(urlErrorBanner).toContainText(
      'only magnet:, http://, and https:// links are supported',
    );

    // Second: unconfigured Fshare host rejected by backend (HTTP 422) and surfaced in role="alert"
    const expected422Promise = page.waitForResponse(
      (res) => res.url().includes('/api/acquisitions') && res.request().method() === 'POST',
    );
    await addDownloadDialog
      .locator('#intake-links-textarea')
      .fill('https://www.fshare.vn/file/UNCONFIGURED123');
    await addDownloadDialog.getByRole('button', { name: /Queue Download/i }).click();
    const acq422Res = await expected422Promise;
    expect(acq422Res.status()).toBe(422);
    await expect(urlErrorBanner).toContainText('No enabled account or plugin can fetch');
    // Clear only Chromium's expected 422 resource log from this intentional negative test
    for (let idx = diag.consoleErrors.length - 1; idx >= 0; idx--) {
      if (
        diag.consoleErrors[idx]?.includes('/api/acquisitions') &&
        diag.consoleErrors[idx]?.includes('status of 422')
      ) {
        diag.consoleErrors.splice(idx, 1);
      }
    }

    // Modal stays open on validation/intake failure and dismisses cleanly on Escape
    await page.keyboard.press('Escape');
    await expect(addDownloadDialog).toHaveCount(0);

    // 3b. Submitting a relative path in /arr/settings Root Folder form shows user-readable validation alert
    await page.goto(`${flasharrServer.baseURL}/arr/settings`);
    await waitForAppShellReady(page);
    await page.getByRole('button', { name: /Add Movie root folder/i }).click();
    const rootInput = page.locator('#new-root-folder-input');
    await rootInput.fill('relative/path/without/leading-slash');
    await rootInput.press('Enter');
    await expect(
      page.getByRole('dialog', { name: /Add Root Folder/i }).getByRole('alert'),
    ).toContainText('Root folder path must be an absolute path starting with "/"');

    // ─────────────────────────────────────────────────────────────────────────
    // 4. End-to-End Keyboard Logout & Keyboard `Enter` Re-Authentication
    // ─────────────────────────────────────────────────────────────────────────
    await page.goto(`${flasharrServer.baseURL}/settings?tab=general`);
    await waitForAppShellReady(page);
    await expect(page.locator('#settings-tabpanel-general')).toBeVisible();

    const signOutBtn = page
      .locator('#settings-tabpanel-general')
      .getByRole('button', { name: /Sign Out/i });
    await expect(signOutBtn).toBeVisible();
    await signOutBtn.focus();
    await page.keyboard.press('Enter');

    // AuthGate Sign in form renders immediately upon logout
    await expect(page.getByRole('heading', { name: 'Sign in' })).toBeVisible();
    const authGateAudit = await runDomAccessibilityAndContrastAudit(page, {
      requireNavLandmark: false,
    });
    expect(authGateAudit.namelessControls).toEqual([]);
    expect(authGateAudit.contrastFailures).toEqual([]);

    // Verify wrong password submitted via keyboard Enter shows role="alert" error without crashing
    await diag.withExpectedUnauthorized(async () => {
      await page.locator('input[name="username"]').fill(E2E_ADMIN_USERNAME);
      await page.locator('input[name="password"]').fill('incorrect-password-attempt-123');
      await page.locator('input[name="password"]').press('Enter');
      await expect(page.locator('.gate [role="alert"]')).toBeVisible();
    });

    // Sign back in via keyboard Enter with valid administrator credentials
    await page.locator('input[name="username"]').fill(E2E_ADMIN_USERNAME);
    await page.locator('input[name="password"]').fill(E2E_ADMIN_PASSWORD);
    await page.locator('input[name="password"]').press('Enter');

    await waitForAppShellReady(page);
    await expect(page.locator('main.main-viewport')).toBeVisible();

    const meAfterRelogin = await page.evaluate(async () => {
      const res = await fetch('/api/auth/me');
      return { status: res.status, body: await res.json() };
    });
    expect(meAfterRelogin.status).toBe(200);
    expect(meAfterRelogin.body.user.username).toBe(E2E_ADMIN_USERNAME);

    diag.assertClean('05-keyboard-modals-forms-and-auth');
  });

  test('Obsidian desktop routes share shell geometry, a single visible h1 and keyboard focus', async ({
    page,
    context,
    flasharrServer,
  }) => {
    await bootstrapAuthenticatedContext(flasharrServer, context);
    const diag = attachStrictDiagnostics(page);
    await page.emulateMedia({ reducedMotion: 'reduce' });
    for (const [path, title] of [
      ['/', 'Dashboard'],
      ['/downloads', 'Downloads'],
      ['/settings?tab=general', 'Settings'],
    ]) {
      await page.goto(`${flasharrServer.baseURL}${path}`);
      await waitForAppShellReady(page);
      const heading = page.getByRole('heading', { level: 1 });
      await expect(heading).toHaveCount(1);
      await expect(heading).toHaveAccessibleName(title);
      await expect(heading).toBeVisible();
      await expect(heading).toBeInViewport({ ratio: 1 });
      await expect(heading).toHaveCSS('font-size', '24px');
      await expect(heading).toHaveCSS('font-family', /^(Outfit|"Outfit"),/);
      expect(
        await heading.evaluate((el) => el.getBoundingClientRect().height),
      ).toBeGreaterThanOrEqual(24);
      if (title === 'Settings') {
        await expect(page.getByRole('tablist', { name: 'Settings sections' })).toBeVisible();
      }

      const root = page.locator('html');
      const header = page.locator('header.desktop-header');
      const sidebar = page.locator('nav.glass-sidebar');
      await expect(root).toHaveCSS('--cui-sidebar-width', '280px');
      await expect(root).toHaveCSS('--cui-sidebar-collapsed-width', '96px');
      await expect(root).toHaveCSS('--cui-header-height', '72px');
      await expect(root).toHaveCSS('--cui-screen-margin', '32px');
      await expect(sidebar).toHaveCSS('width', '280px');
      await expect(header).toHaveCSS('height', '72px');
      await expect(header).toHaveCSS('padding-inline-start', '32px');
      await page.keyboard.press('Tab');
      const focused = page.locator(':focus-visible');
      await expect(focused).toBeInViewport();
      await expect(focused).toHaveCSS('outline-color', 'rgb(0, 243, 255)');
      await expect(focused).toHaveCSS('outline-style', 'solid');
      await expect(focused).toHaveCSS('outline-width', '2px');
      await expect(focused).toHaveCSS('outline-offset', '2px');

      const collapse = sidebar.getByRole('button', { name: 'Collapse sidebar', expanded: true });
      const expand = sidebar.getByRole('button', { name: 'Expand sidebar', expanded: false });
      await collapse.press('Enter');
      await expect(expand).toBeFocused();
      await expect(sidebar).toHaveCSS('width', '96px');
      await expect(sidebar.getByRole('link', { name: title, exact: true })).toHaveAttribute(
        'aria-current',
        'page',
      );
      await page.keyboard.press('Space');
      await expect(collapse).toBeFocused();
      await expect(sidebar).toHaveCSS('width', '280px');
    }

    diag.assertClean('05-obsidian-system-geometry');
  });
});
