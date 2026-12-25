import {
  assertCyberDarkBackground,
  attachStrictDiagnostics,
  bootstrapAuthenticatedContext,
  expect,
  test,
  waitForAppShellReady,
} from './fixtures';

test.describe('03 · Embedded *arr Engine, Pure-Rust MediaProbe, Bazarr-Lite & Integrations', () => {
  test('verifies 4-stage pipeline, Vietnamese VIP profile, disk adoption scan, probed 2160p/HEVC/EN+VI badges, SubtitleModal, tasks, 6,178 Fshare folders, public trackers, M10 auth, migration & logs', async ({
    page,
    context,
    flasharrServer,
  }) => {
    // Bootstrap admin session + download/library settings, leaving root_folders registration
    // to be exercised interactively in /arr/settings!
    await bootstrapAuthenticatedContext(flasharrServer, context, {
      configureLibraryRoots: false,
    });
    const diag = attachStrictDiagnostics(page);

    // ─────────────────────────────────────────────────────────────────────────
    // 1. Quality Profiles & Disk Scan (`/arr/settings`)
    // ─────────────────────────────────────────────────────────────────────────
    await page.goto(`${flasharrServer.baseURL}/arr/settings`);
    await waitForAppShellReady(page);
    await assertCyberDarkBackground(page, '/arr/settings');

    // Verify 4-stage priority pipeline banner (Fshare VIP -> TorBox -> Direct HTTP -> Native BitTorrent)
    const priorityBanner = page.locator('.priority-banner');
    await expect(priorityBanner).toBeVisible();
    const stepTitles = await priorityBanner.locator('.priority-step .step-title').allTextContents();
    expect(stepTitles).toHaveLength(4);
    expect(stepTitles[0]).toContain('Fshare VIP');
    expect(stepTitles[1]).toContain('TorBox');
    expect(stepTitles[2]).toContain('Direct HTTP');
    expect(stepTitles[3]).toContain('Native BitTorrent');

    // Verify seeded `Vietnamese VIP Preferred` quality profile
    const qpSection = page.locator('.qp-card');
    await expect(qpSection).toContainText('Vietnamese VIP Preferred');

    // Register Movies root folder under Movies · Radarr-Lite scope
    await page.getByRole('button', { name: /Add Movie root folder/i }).click();
    await page.locator('#new-root-folder-input').fill(flasharrServer.dirs.movies);
    await page.getByRole('button', { name: 'Add root folder', exact: true }).click();
    await expect(page.locator('.root-list')).toContainText(flasharrServer.dirs.movies);

    // Switch to TV Series · Sonarr-Lite scope and register TV root folder
    await page.getByRole('tab', { name: /TV Series · Sonarr-Lite/i }).click();
    await expect(page.getByRole('tab', { name: /TV Series · Sonarr-Lite/i })).toHaveAttribute(
      'aria-selected',
      'true',
    );
    await page.getByRole('button', { name: /Add TV Series root folder/i }).click();
    await page.locator('#new-root-folder-input').fill(flasharrServer.dirs.tv);
    await page.getByRole('button', { name: 'Add root folder', exact: true }).click();
    await expect(page.locator('.root-list')).toContainText(flasharrServer.dirs.tv);

    // Also persist movies_root & series_root into /api/settings/library so Settings -> Logs
    // displays all 3 mounted disk capacity bars (Download, Movies, Series).
    await page.evaluate(
      async ({ movies, tv }) => {
        await fetch('/api/settings/library', {
          method: 'PUT',
          headers: { 'content-type': 'application/json' },
          body: JSON.stringify({
            movies_root: movies,
            series_root: tv,
            link_kind: 'hardlink',
            symlink_real_base: null,
          }),
        });
      },
      { movies: flasharrServer.dirs.movies, tv: flasharrServer.dirs.tv },
    );

    // Click "Scan Existing Disk Folders" across all configured roots
    await page.getByRole('button', { name: 'Disk scanner', exact: true }).click();
    await page.locator('#disk-scan-scope').selectOption('all');
    await page.getByRole('button', { name: /Scan Existing Disk Folders/i }).click();

    const scanReport = page.getByTestId('disk-scan-report');
    await expect(scanReport).toBeVisible({ timeout: 15_000 });

    const statMap = await scanReport.locator('.scan-stat').evaluateAll((nodes) => {
      const out: Record<string, string> = {};
      for (const node of nodes) {
        const val = node.querySelector('.stat-val')?.textContent?.trim() ?? '';
        const lbl = node.querySelector('.stat-lbl')?.textContent?.trim() ?? '';
        if (lbl) out[lbl] = val;
      }
      return out;
    });

    expect(statMap['Movies adopted']).toBe('1');
    expect(statMap['Series adopted']).toBe('1');
    expect(statMap['Episodes linked']).toBe('2');
    expect(statMap['Files probed']).toBe('2');
    expect(Number(statMap['.vi / .en subs linked'])).toBeGreaterThanOrEqual(1);

    // ─────────────────────────────────────────────────────────────────────────
    // 2. Library, Probed Media Tracks & Bazarr-Lite Modal
    //    (`/library`, `/movie/[id]`, `/library/series/[id]`)
    // ─────────────────────────────────────────────────────────────────────────
    await page.goto(`${flasharrServer.baseURL}/library`);
    await waitForAppShellReady(page);

    // Default TV tab shows adopted Severance (2022) series card
    await page.locator('.filter-bar .media-toggle button', { hasText: /^TV$/i }).click();
    const severanceCard = page.locator('.media-card', { hasText: 'Severance' }).first();
    await expect(severanceCard).toBeVisible();
    await expect(severanceCard).toContainText('2/2');

    // Click into Severance TV detail page (`/tv/[tvdbId]`) from Library with zero 404s
    const tvDetail404s: string[] = [];
    const record404 = (res: { status: () => number; url: () => string }) => {
      if (res.status() === 404) {
        tvDetail404s.push(res.url());
      }
    };
    page.on('response', record404);
    await severanceCard.click();
    await expect(page).toHaveURL(/\/tv\/\d+/);
    await expect(page.locator('h1.detail-title')).toHaveText('Severance');
    await expect(page.locator('.detail-sidebar').last()).toContainText('In library');
    await expect(page.locator('.episodes-list')).toContainText('Episode 1');
    await expect(page.locator('.episodes-list')).toContainText('Episode 2');
    const filesAndSubsLink = page
      .locator('.detail-sidebar')
      .last()
      .getByRole('link', { name: /Files & Subtitles/i });
    await expect(filesAndSubsLink).toBeVisible();
    await filesAndSubsLink.click();
    await expect(page).toHaveURL(/\/library\/series\/\d+/);
    await expect(page.locator('.hero-info h1')).toHaveText('Severance');

    // Boundary / invalid /tv/:id parameter renders ErrorState cleanly with zero 404 requests
    await page.goto(`${flasharrServer.baseURL}/tv/0`);
    await waitForAppShellReady(page);
    await expect(page.locator('body')).toContainText('Invalid series identifier.');
    page.off('response', record404);
    expect(tvDetail404s).toEqual([]);

    // Return to Library and switch to Movies tab to assert adopted Inception (2010) card renders
    await page.goto(`${flasharrServer.baseURL}/library`);
    await waitForAppShellReady(page);
    await page.locator('.filter-bar .media-toggle button', { hasText: /^Movies$/i }).click();
    const inceptionCard = page.locator('.media-card', { hasText: 'Inception' }).first();
    await expect(inceptionCard).toBeVisible();

    // Click into Inception detail page (`/movie/[id]`)
    await inceptionCard.click();
    await expect(page).toHaveURL(/\/movie\/\d+/);
    await expect(page.locator('h1.detail-title')).toHaveText('Inception');
    await expect(page.locator('.detail-sidebar')).toContainText('In library');
    await expect(page.locator('.detail-sidebar')).toContainText('Acquired');

    // Resolve catalog file_id & series library_id so we also verify pure-Rust MediaProbe
    // stream badges (`2160p` / `HEVC` / `EN`) on both `/movie/[id]?file_id=...` and `/library/series/[id]`!
    const catalogIds = await page.evaluate(async () => {
      const [moviesRes, seriesRes] = await Promise.all([
        fetch('/api/library/movies').then((r) => r.json()),
        fetch('/api/library/series').then((r) => r.json()),
      ]);
      const movie = moviesRes.items?.[0];
      const series = seriesRes.items?.[0];
      const seriesDetail = series
        ? await fetch(`/api/library/series/${series.library_id}`).then((r) => r.json())
        : null;
      const epFileId: number | null =
        seriesDetail?.episodes?.find(
          (ep: { file_id?: number | null }) => typeof ep.file_id === 'number' && ep.file_id > 0,
        )?.file_id ?? null;

      // Find movie file_id by probing file IDs 1..4 for movie_id match
      let movieFileId: number | null = null;
      for (const candidateId of [1, 2, 3, 4]) {
        const fRes = await fetch(`/api/subtitles/file/${candidateId}`);
        if (fRes.ok) {
          const fJson = await fRes.json();
          if (
            typeof fJson?.relative_path === 'string' &&
            fJson.relative_path.includes('Inception')
          ) {
            movieFileId = candidateId;
            break;
          }
        }
      }
      return {
        movieTmdbId: movie?.tmdb_id as number,
        movieFileId,
        seriesLibraryId: series?.library_id as number,
        epFileId,
      };
    });

    expect(catalogIds.movieFileId).not.toBeNull();
    expect(catalogIds.seriesLibraryId).toBeGreaterThan(0);
    expect(catalogIds.epFileId).not.toBeNull();

    // Verify pure-Rust MediaProbe badges on Inception detail page (`/movie/[id]?file_id=...`)
    await page.goto(
      `${flasharrServer.baseURL}/movie/${catalogIds.movieTmdbId}?file_id=${catalogIds.movieFileId}`,
    );
    await waitForAppShellReady(page);
    const movieTracksStrip = page.getByTestId('media-tracks-badges');
    await expect(movieTracksStrip).toContainText('2160p');
    await expect(movieTracksStrip).toContainText('HEVC');
    await expect(movieTracksStrip).toContainText('EN EMB');

    // Open Bazarr-lite Subtitles (VI/EN) modal on Movie detail page, verify probed inventory, then close
    await movieTracksStrip.getByRole('button', { name: /Subtitles \(VI\/EN\)/i }).click();
    const movieSubDialog = page.getByRole('dialog', {
      name: /Subtitles manager for Inception/i,
    });
    await expect(movieSubDialog).toBeVisible();
    await expect(movieSubDialog).toContainText('Probed Media Streams & Active Subtitles');
    await expect(movieSubDialog).toContainText('2160p');
    await expect(movieSubDialog).toContainText('HEVC');
    await expect(movieSubDialog).toContainText('EN EMB');
    await movieSubDialog.getByRole('button', { name: 'Close subtitle manager' }).click();
    await expect(movieSubDialog).toHaveCount(0);

    // Navigate to Severance series detail page (`/library/series/[id]`)
    await page.goto(`${flasharrServer.baseURL}/library/series/${catalogIds.seriesLibraryId}`);
    await waitForAppShellReady(page);
    await expect(page.locator('.hero-info h1')).toHaveText('Severance');
    await expect(page.locator('.episode-row')).toHaveCount(2);
    await expect(page.locator('.episode-list')).toContainText('S01E01');
    await expect(page.locator('.episode-list')).toContainText('S01E02');

    // Verify pure-Rust MediaProbe stream badges + `.vi.srt` sidecar + embedded `eng` on S01E01
    const ep1Tracks = page.locator('.episode-row').first().getByTestId('media-tracks-badges');
    await expect(ep1Tracks).toContainText('2160p');
    await expect(ep1Tracks).toContainText('HEVC');
    await expect(ep1Tracks).toContainText('VI .srt');
    await expect(ep1Tracks).toContainText('EN EMB');

    // Open interactive Bazarr-lite Subtitles (VI/EN) modal on Severance S01E01
    await ep1Tracks.getByRole('button', { name: /Subtitles \(VI\/EN\)/i }).click();
    const seriesSubDialog = page.getByRole('dialog', {
      name: /Subtitles manager for Severance/i,
    });
    await expect(seriesSubDialog).toBeVisible();
    await expect(seriesSubDialog).toContainText('S01E01');
    await expect(seriesSubDialog).toContainText('2160p');
    await expect(seriesSubDialog).toContainText('HEVC');
    await expect(seriesSubDialog).toContainText('VI .srt');
    await expect(seriesSubDialog).toContainText('EN EMB');
    await expect(
      seriesSubDialog.getByRole('button', {
        name: /1-Click Auto Fetch \(VI \+ EN\)/i,
      }),
    ).toBeVisible();
    await expect(seriesSubDialog.getByRole('button', { name: /Search Subtitles/i })).toBeEnabled();
    await seriesSubDialog.getByRole('button', { name: 'Close subtitle manager' }).click();
    await expect(seriesSubDialog).toHaveCount(0);

    // ─────────────────────────────────────────────────────────────────────────
    // 3. Automation Tasks (`/arr/tasks`)
    // ─────────────────────────────────────────────────────────────────────────
    await page.goto(`${flasharrServer.baseURL}/arr/tasks`);
    await waitForAppShellReady(page);
    await expect(page.locator('.ops-deck')).toContainText('5 supervised jobs');

    const rescanRow = page.locator('tbody tr', {
      hasText: 'Library Disk Rescan',
    });
    await expect(rescanRow).toBeVisible();

    const runTaskResponsePromise = page.waitForResponse(
      (res) => res.url().includes('/api/arr/tasks/run') && res.request().method() === 'POST',
    );
    await rescanRow.getByRole('button', { name: /Run Now/i }).click();
    const runTaskRes = await runTaskResponsePromise;
    expect(runTaskRes.status()).toBeLessThan(300);
    await expect(rescanRow.locator('.ts-sub.executed')).toBeVisible({
      timeout: 10_000,
    });

    // ─────────────────────────────────────────────────────────────────────────
    // 4. Bundled 6,178 Fshare Folders (`Settings -> Sources`)
    // ─────────────────────────────────────────────────────────────────────────
    await page.goto(`${flasharrServer.baseURL}/settings?tab=sources`);
    await waitForAppShellReady(page);
    const sourcesPanel = page.locator('#settings-tabpanel-sources');
    await expect(sourcesPanel).toBeVisible();

    const importResponsePromise = page.waitForResponse(
      (res) =>
        res.url().includes('/api/catalog/sources/import') && res.request().method() === 'POST',
      { timeout: 60_000 },
    );
    await sourcesPanel.getByRole('button', { name: /Manage Folders/i }).click();
    const fshareDialog = page.getByRole('dialog', { name: /Manage Fshare Catalog Sources/i });
    await expect(fshareDialog).toBeVisible();
    await fshareDialog.getByRole('button', { name: /Load Bundled List/i }).click();
    const importRes = await importResponsePromise;
    expect(importRes.status()).toBe(200);
    await expect(fshareDialog.locator('.catalog-feedback-ok')).toContainText(
      /Bundled list loaded/i,
      {
        timeout: 60_000,
      },
    );
    await fshareDialog.getByRole('button', { name: 'Done', exact: true }).click();
    await expect(fshareDialog).toHaveCount(0);

    const manageLabel =
      (await sourcesPanel.getByRole('button', { name: /Manage Folders/i }).textContent()) ?? '';
    const importedFolderCount = Number.parseInt(manageLabel.replace(/[^0-9]/g, ''), 10);
    expect(importedFolderCount).toBeGreaterThan(6000);

    // ─────────────────────────────────────────────────────────────────────────
    // 5. Legacy `?tab=indexers` redirects cleanly to `Sources` (Prowlarr lives there)
    // ─────────────────────────────────────────────────────────────────────────
    await page.goto(`${flasharrServer.baseURL}/settings?tab=indexers`);
    await waitForAppShellReady(page);
    await expect(page.locator('#settings-tabpanel-sources')).toBeVisible();
    await expect(page.locator('#settings-tabpanel-sources')).toContainText(/Prowlarr/i);

    // ─────────────────────────────────────────────────────────────────────────
    // 6. M10 Authentication Status (`Settings -> General`)
    // ─────────────────────────────────────────────────────────────────────────
    await page.goto(`${flasharrServer.baseURL}/settings?tab=general`);
    await waitForAppShellReady(page);
    const generalPanel = page.locator('#settings-tabpanel-general');
    await expect(generalPanel).toBeVisible();
    await expect(generalPanel).toContainText('Authentication & trusted proxy SSO');
    await expect(generalPanel).toContainText('Mode: builtin');
    await expect(generalPanel).toContainText('Local session');
    await expect(generalPanel).toContainText('Set · hashed');

    // ─────────────────────────────────────────────────────────────────────────
    // 7. Radarr / Sonarr Importer Form (`Settings -> Migration & Scan`)
    // ─────────────────────────────────────────────────────────────────────────
    await page.goto(`${flasharrServer.baseURL}/settings`);
    await waitForAppShellReady(page);
    await page.getByText('Migrate from Arr Suite', { exact: true }).click();
    const migrationPanel = page.locator('#settings-tabpanel-migration');
    await expect(migrationPanel).toBeVisible();
    await expect(migrationPanel).toContainText('Connect to Arr Suite');
    await expect(migrationPanel.getByRole('radio', { name: /Radarr \(Movies\)/i })).toBeVisible();
    await expect(
      migrationPanel.getByRole('radio', { name: /Sonarr \(TV Series\)/i }),
    ).toBeVisible();
    await expect(migrationPanel.locator('#arr-migrate-url')).toBeVisible();
    await expect(migrationPanel.locator('#arr-migrate-apikey')).toBeVisible();
    await expect(migrationPanel.getByText('Import into Flasharr')).toHaveCount(0);
    await page.route('**/api/library/migrate/arr/preview', (route) =>
      route.fulfill({
        json: {
          app_name: 'Radarr',
          version: '5.0',
          root_folders: ['/movies'],
          quality_profiles: 1,
          tags: 0,
          titles_count: 2,
          monitored_count: 1,
          episodes_count: 0,
          files_count: 1,
        },
      }),
    );
    await page.route('**/api/library/migrate/arr', (route) =>
      route.fulfill({
        json: {
          movies_imported: 2,
          series_imported: 0,
          root_folders_imported: 1,
          profiles_imported: 1,
          episodes_imported: 0,
          files_linked: 1,
          wanted_queued: 0,
        },
      }),
    );
    await migrationPanel.locator('#arr-migrate-url').fill('radarr.local:7878');
    await migrationPanel.locator('#arr-migrate-apikey').fill('fixture-key');
    await migrationPanel.getByText('Test connection and preview').click();
    await expect(migrationPanel).toContainText('http://radarr.local:7878');
    await migrationPanel.getByText('Import into Flasharr').click();
    await expect(migrationPanel).toContainText('Import complete');
    await migrationPanel.getByText('Add Jellyfin').click();
    await expect(migrationPanel.getByText('Base URL', { exact: true })).toBeVisible();
    await migrationPanel.getByText('Cancel', { exact: true }).click();
    await page.setViewportSize({ width: 390, height: 844 });
    await migrationPanel.getByText('Import from Sonarr').click();
    await expect(migrationPanel.locator('#arr-migrate-apikey')).toHaveValue('');
    await expect(migrationPanel.locator('#arr-migrate-url')).toHaveAttribute('placeholder', /8989/);
    await migrationPanel.getByText('Scan existing folders').click();
    await expect(migrationPanel.locator('#disk-scan-override')).toBeVisible();
    await page.setViewportSize({ width: 1440, height: 900 });

    // ─────────────────────────────────────────────────────────────────────────
    // 8. Live Server Logs & Mounted Disk Storage Bars (`Settings -> Logs`)
    // ─────────────────────────────────────────────────────────────────────────
    await page.goto(`${flasharrServer.baseURL}/settings?tab=logs`);
    await waitForAppShellReady(page);
    const logsPanel = page.locator('#settings-tabpanel-logs');
    await expect(logsPanel).toBeVisible();

    // Verify disk storage capacity tiles & progress bars render for configured roots
    const storageTiles = logsPanel.locator('.storage-strip .storage-tile');
    await expect(storageTiles).toHaveCount(3);
    await expect(logsPanel.locator('.storage-strip [role="progressbar"]')).toHaveCount(3);
    await expect(logsPanel.locator('.storage-strip')).toContainText('Mounted');

    // Verify live log entries from the server ring buffer
    await expect(logsPanel.locator('#server-logs-heading')).toHaveText('Server logs');
    await expect
      .poll(async () => logsPanel.locator('.log-row').count(), {
        timeout: 10_000,
      })
      .toBeGreaterThan(0);

    diag.assertClean('03-embedded-arr-and-integrations');
  });

  test('turning monitoring off clears search on add in the dialog and the submitted movie', async ({
    page,
    context,
    flasharrServer,
  }) => {
    await bootstrapAuthenticatedContext(flasharrServer, context);
    const diag = attachStrictDiagnostics(page);
    await page.route('**/api/discovery/movie/45781', (route) =>
      route.fulfill({
        json: {
          item: { tmdb_id: 45781, title: 'Night Crossing', genre_ids: [] },
          genres: [],
          keywords: [],
          release_dates: [],
          budget: null,
          revenue: null,
        },
      }),
    );
    await page.route('**/api/discovery/related/movie/45781', (route) =>
      route.fulfill({ json: { items: [], page: 1, total_pages: 1 } }),
    );
    // Reject the first real submission without enqueuing any library command.
    const submissions: unknown[] = [];
    await page.route('**/api/library/movies', (route) => {
      const request = route.request();
      if (request.method() !== 'POST') return route.continue();
      submissions.push(request.postDataJSON());
      if (submissions.length === 1) {
        return route.fulfill({
          status: 422,
          json: { error: { code: 'validation', message: 'Library folder is not writable' } },
        });
      }
      return route.fulfill({ status: 201, json: { id: 'fixture' } });
    });
    await page.goto(`${flasharrServer.baseURL}/movie/45781`);
    await waitForAppShellReady(page);
    const trigger = page.getByRole('button', { name: /^Add to library$/i });
    await trigger.press('Enter');
    const dialog = page.getByRole('dialog', { name: /Add Night Crossing to library/i });
    const monitor = dialog.getByRole('checkbox', { name: /Monitor this title/i });
    const search = dialog.getByRole('checkbox', { name: /Search on add/i });
    await expect(monitor).not.toBeChecked();
    await expect(search).not.toBeChecked();
    await expect(search).toBeDisabled();
    await monitor.check();
    await search.check();
    await monitor.uncheck();
    await expect(search).toBeDisabled();
    await expect(search).not.toBeChecked();

    const submit = dialog.getByRole('button', { name: /^Add movie to library$/i });
    await expect(submit).toBeEnabled();
    await submit.press('Enter');
    const error = dialog.getByRole('alert');
    await expect(error).toBeVisible();
    await expect(error).toContainText('Library folder is not writable');
    await expect(submit).toBeEnabled();
    await expect
      .poll(() => dialog.evaluate((el) => el.contains(document.activeElement)))
      .toBe(true);
    const optOut = { tmdb_id: 45781, monitored: false, search_on_add: false };
    expect(submissions).toMatchObject([optOut]);
    await page.keyboard.press('Escape');
    await expect(dialog).toHaveCount(0);
    await expect(trigger).toBeFocused();

    await page.keyboard.press('Enter');
    await expect(submit).toBeEnabled();
    await submit.press('Enter');
    await expect(dialog).toHaveCount(0);
    expect(submissions).toMatchObject([optOut, optOut]);
    // Ignore only Chromium's resource message for the single intentional 422 above.
    const expectedError = diag.consoleErrors.findIndex((line) =>
      line.includes(
        `[${flasharrServer.baseURL}/api/library/movies] -> Failed to load resource: the server responded with a status of 422`,
      ),
    );
    if (expectedError !== -1) diag.consoleErrors.splice(expectedError, 1);
    diag.assertClean('03-library-add-opt-in');
  });

  test('verifies library TV detail edge cases: TVDB multi-season vs 1-season TMDB, raw TMDB poster paths, TVDB-only series, and canonical redirect with zero 404s', async ({
    page,
    context,
    flasharrServer,
  }) => {
    await bootstrapAuthenticatedContext(flasharrServer, context);
    const diag = attachStrictDiagnostics(page);

    const tinyPng = Buffer.from(
      'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==',
      'base64',
    );
    let publishSearch: (events: Record<string, unknown>[]) => void = () => {};
    await page.routeWebSocket('**/api/ws', (socket) => {
      const server = socket.connectToServer();
      socket.onMessage((message) => {
        const frame = JSON.parse(String(message));
        if (frame.topic === 'search:tv-ui-check') {
          if (frame.type === 'subscribe') {
            socket.send(JSON.stringify({ type: 'subscribed', topic: frame.topic, latest: 0 }));
            let seq = 0;
            publishSearch = (events) =>
              socket.send(
                JSON.stringify({
                  type: 'events',
                  topic: frame.topic,
                  latest: seq + events.length,
                  items: events.map((event) => ({ seq: ++seq, event })),
                }),
              );
            publishSearch([
              { kind: 'search_source_started', source: 'fshare-catalog', label: 'Fshare' },
              { kind: 'search_source_started', source: 'tracker', label: 'Nyaa' },
            ]);
          }
        } else server.send(message);
      });
    });
    const observed404s: string[] = [];
    const seasonRequests: string[] = [];

    page.on('response', (res) => {
      if (res.status() === 404) {
        observed404s.push(`${res.request().method()} ${res.url()}`);
      }
    });

    const soloSeriesItem = {
      library_id: 10,
      library: 'sonarr',
      title: 'Solo Leveling',
      year: 2024,
      monitored: true,
      has_file: true,
      path: '/media/tv/Solo Leveling (2024)',
      season_count: 2,
      episode_file_count: 2,
      total_episode_count: 2,
      runtime_minutes: null,
      air_date: null,
      quality_profile: 'Vietnamese VIP Preferred',
      delay_profile: null,
      tags: [],
      root_folder_path: '/media/tv',
      size_on_disk: 12_000_000_000,
      status: 'continuing',
      genres: ['Animation', 'Action & Adventure'],
      rating: 8.6,
      poster: '/solo-poster.jpg',
      tmdb_id: 127532,
      tvdb_id: 389597,
      collection: null,
      acquisition: null,
    };

    const grootSeriesItem = {
      library_id: 38,
      library: 'sonarr',
      title: 'I Am Groot',
      year: 2022,
      monitored: true,
      has_file: true,
      path: '/media/tv/I Am Groot (2022)',
      season_count: 2,
      episode_file_count: 2,
      total_episode_count: 2,
      runtime_minutes: null,
      air_date: null,
      quality_profile: 'Standard 1080p',
      delay_profile: null,
      tags: [],
      root_folder_path: '/media/tv',
      size_on_disk: 4_000_000_000,
      status: 'ended',
      genres: ['Animation', 'Comedy'],
      rating: 7.2,
      poster: '/groot-poster.jpg',
      tmdb_id: null,
      tvdb_id: 393201,
      collection: null,
      acquisition: null,
    };

    await page.route('**/api/images/**', async (route) => {
      await route.fulfill({
        status: 200,
        contentType: 'image/png',
        body: tinyPng,
      });
    });

    await page.route('**/api/library/series', async (route) => {
      if (route.request().method() !== 'GET') {
        await route.continue();
        return;
      }
      await route.fulfill({
        status: 200,
        contentType: 'application/json',
        body: JSON.stringify({
          total: 2,
          items: [soloSeriesItem, grootSeriesItem],
        }),
      });
    });

    await page.route('**/api/library/series/10', async (route) => {
      await route.fulfill({
        status: 200,
        contentType: 'application/json',
        body: JSON.stringify({
          series: soloSeriesItem,
          episodes: [
            {
              season: 1,
              episode: 1,
              title: 'I’m Used to It',
              air_date: 1_704_499_200_000,
              has_file: true,
              file_id: null,
              file_path: '/media/tv/Solo Leveling (2024)/Season 01/S01E01.mkv',
            },
            {
              season: 2,
              episode: 1,
              title: 'You Aren’t E-Rank, Are You?',
              air_date: 1_736_035_200_000,
              has_file: true,
              file_id: null,
              file_path: '/media/tv/Solo Leveling (2024)/Season 02/S02E01.mkv',
            },
          ],
        }),
      });
    });

    await page.route('**/api/library/series/38', async (route) => {
      await route.fulfill({
        status: 200,
        contentType: 'application/json',
        body: JSON.stringify({
          series: grootSeriesItem,
          episodes: [
            {
              season: 1,
              episode: 1,
              title: 'Groot’s First Steps',
              air_date: 1_660_089_600_000,
              has_file: true,
              file_id: null,
              file_path: '/media/tv/I Am Groot (2022)/Season 01/S01E01.mkv',
            },
            {
              season: 2,
              episode: 1,
              title: 'Are You My Groot?',
              air_date: 1_693_958_400_000,
              has_file: true,
              file_id: null,
              file_path: '/media/tv/I Am Groot (2022)/Season 02/S02E01.mkv',
            },
          ],
        }),
      });
    });

    await page.route('**/api/discovery/series/127532', async (route) => {
      await route.fulfill({
        status: 200,
        contentType: 'application/json',
        body: JSON.stringify({
          item: {
            tmdb_id: 127532,
            title: 'Solo Leveling',
            original_title: '俺だけレベルアップな件',
            poster_path: '/solo-poster.jpg',
            backdrop_path: '/solo-backdrop.jpg',
            overview: 'Ten years ago, the Gate appeared.',
            release_date: '2024-01-07',
            vote_average: 8.6,
            genre_ids: [16],
            media_type: 'series',
            library: null,
            acquisition_state: null,
          },
          aliases: [],
          // TMDB groups all episodes into Season 1 only (no Season 2 on TMDB!)
          seasons: [
            {
              number: 1,
              episode_count: 12,
              name: 'Season 1',
              overview: 'Season 1 overview',
              poster_path: '/s1.jpg',
              air_date: '2024-01-07',
            },
          ],
          tagline: 'Arise.',
          runtime: 24,
          status: 'Returning Series',
          revenue: null,
          budget: null,
          original_language: 'ja',
          genres: [{ id: 16, name: 'Animation' }],
          keywords: [],
          belongs_to_collection: null,
          release_dates: [],
          content_ratings: [{ country: 'US', rating: 'TV-MA' }],
          number_of_seasons: 1,
          number_of_episodes: 12,
          episode_run_time: [24],
          imdb_id: 'tt21209876',
          tvdb_id: 389597,
        }),
      });
    });

    await page.route('**/api/discovery/series/127532/season/*', async (route) => {
      const url = route.request().url();
      seasonRequests.push(url);
      if (url.endsWith('/season/1')) {
        await route.fulfill({
          status: 200,
          contentType: 'application/json',
          body: JSON.stringify({
            season_number: 1,
            name: 'Season 1',
            overview: 'Season 1',
            poster_path: '/s1.jpg',
            episodes: [
              {
                id: 1001,
                name: 'I’m Used to It',
                overview: 'TMDB enriched synopsis for S01E01.',
                still_path: '/still1.jpg',
                air_date: '2024-01-07',
                episode_number: 1,
                season_number: 1,
                vote_average: 8.5,
              },
            ],
          }),
        });
        return;
      }
      // Real TMDB returns 404 for Season 2 because TMDB only has Season 1
      await route.fulfill({
        status: 404,
        contentType: 'application/json',
        body: JSON.stringify({
          error: { code: 'not_found', message: 'TMDB has no season 2' },
        }),
      });
    });

    await page.route('**/api/discovery/related/series/127532', async (route) => {
      await route.fulfill({
        status: 200,
        contentType: 'application/json',
        body: JSON.stringify({ items: [], page: 1, total_pages: 0, header: null }),
      });
    });

    // 1. Verify /library proxies raw TMDB `/solo-poster.jpg` through `/api/images/w342/solo-poster.jpg`
    await page.goto(`${flasharrServer.baseURL}/library`);
    await waitForAppShellReady(page);

    const soloCard = page.locator('.media-card', { hasText: 'Solo Leveling' }).first();
    await expect(soloCard).toBeVisible();
    await expect(soloCard.locator('img.poster')).toHaveAttribute(
      'src',
      '/api/images/w342/solo-poster.jpg',
    );

    // 2. Click Solo Leveling -> `/tv/389597`, verify TMDB S1 enrichment + S2 selection with 0 TMDB 404s
    await soloCard.click();
    await expect(page).toHaveURL(/\/tv\/389597$/);
    await expect(page.locator('h1.detail-title')).toHaveText('Solo Leveling');
    await expect(page.locator('.episodes-list')).toContainText(
      'TMDB enriched synopsis for S01E01.',
    );
    expect(seasonRequests).toHaveLength(1);

    const seasonSelect = page.getByLabel('Select season');
    await expect(seasonSelect).toBeVisible();
    await seasonSelect.selectOption('2');
    await expect(page.locator('.episodes-list')).toContainText('You Aren’t E-Rank, Are You?');
    // Must NOT have called `/api/discovery/series/127532/season/2` (which 404s on TMDB)
    expect(seasonRequests).toHaveLength(1);

    // 3. Follow `Files & Subtitles` -> `/library/series/10` and verify hero poster uses `/api/images/w500/...`
    await page
      .locator('.detail-sidebar')
      .last()
      .getByRole('link', { name: /Files & Subtitles/i })
      .click();
    await expect(page).toHaveURL(/\/library\/series\/10$/);
    await expect(page.locator('.hero-poster img')).toHaveAttribute(
      'src',
      '/api/images/w500/solo-poster.jpg',
    );

    // 4. Verify TVDB-only series (`tmdb_id: null`, `/tv/393201` I Am Groot) renders rating, genres & seasons with 0 404s
    await page.goto(`${flasharrServer.baseURL}/tv/393201`);
    await waitForAppShellReady(page);
    await expect(page.locator('h1.detail-title')).toHaveText('I Am Groot');
    await expect(page.locator('.detail-hero')).toContainText('7.2');
    await expect(page.locator('.detail-hero')).toContainText('Animation / Comedy');
    await expect(page.locator('.episodes-list')).toContainText('Groot’s First Steps');
    await page.getByLabel('Select season').selectOption('2');
    await expect(page.locator('.episodes-list')).toContainText('Are You My Groot?');

    // 5. Verify legacy TMDB route `/tv/127532` canonicalizes to `/tv/389597` cleanly
    await page.goto(`${flasharrServer.baseURL}/tv/127532`);
    await expect(page).toHaveURL(/\/tv\/389597$/);
    await expect(page.locator('h1.detail-title')).toHaveText('Solo Leveling');

    // Smart Search: known season denominator, multi-source union, unverified packs.
    await page.route('**/api/discovery/series/127532/season/1', (route) =>
      route.fulfill({
        json: {
          season_number: 1,
          name: 'Season 1',
          overview: null,
          poster_path: null,
          episodes: [1, 2, 3, 4, 5, 6].map((n) => ({
            id: n,
            name: `Episode ${n}`,
            overview: null,
            still_path: null,
            air_date: '2024-01-07',
            episode_number: n,
            season_number: 1,
            vote_average: null,
          })),
        },
      }),
    );
    await page.route('**/api/library/series/10', (route) =>
      route.fulfill({
        json: {
          series: soloSeriesItem,
          episodes: [1, 2, 3, 4].map((n) => ({
            season: 1,
            episode: n,
            title: `Episode ${n}`,
            air_date: null,
            has_file: n === 1,
            file_id: null,
            file_path: null,
          })),
        },
      }),
    );
    let connectSearch: () => void = () => {};
    await page.route('**/api/searches', async (route) => {
      const request = route.request().postDataJSON();
      await new Promise<void>((resolve) => {
        connectSearch = resolve;
      });
      await route.fulfill({ json: { id: 'tv-ui-check', topic: 'search:tv-ui-check', ...request } });
    });
    await page.route('**/api/searches/tv-ui-check/verdicts?*', (route) =>
      route.fulfill({ json: [] }),
    );
    await page.route('**/api/searches/tv-ui-check', (route) => route.fulfill({ status: 204 }));
    await page.getByRole('button', { name: 'Interactive search Season 1', exact: true }).click();
    const searchDialog = page.getByRole('dialog', { name: 'Smart Search', exact: true });
    await expect(searchDialog.getByText('Connecting to sources', { exact: true })).toBeVisible();
    connectSearch();
    await expect(searchDialog.getByText('Scanning sources', { exact: true })).toBeVisible();
    await expect(searchDialog.locator('[role="progressbar"]')).toHaveAttribute(
      'aria-valuenow',
      '0',
    );
    await page.setViewportSize({ width: 390, height: 844 });
    expect(await searchDialog.evaluate((node) => node.scrollWidth <= node.clientWidth)).toBe(true);
    await page.setViewportSize({ width: 1440, height: 900 });
    const row = (id: string, episode: number, source: string) => ({
      id,
      name: `Solo.Leveling.S01E0${episode}.1080p`,
      coverage: { kind: 'episodes', season: 1, episodes: [episode] },
      quality: 1080,
      size_bytes: 1000000,
      seeders: 5,
      cache: { kind: 'unknown' },
      candidates: [id],
      sources: [source],
    });
    const rows = [
      row('candidate-2', 2, 'fshare-catalog'),
      row('candidate-3', 3, 'tracker'),
      {
        ...row('pack', 1, 'tracker'),
        name: 'Solo.Leveling.S01.Complete',
        coverage: { kind: 'season_pack', season: 1 },
      },
    ];
    publishSearch([
      {
        kind: 'search_candidates',
        rows,
        placements: rows.map((r, index) => ({ candidate: r.candidates[0], index })),
      },
      { kind: 'search_source_finished', source: 'fshare-catalog', count: 1 },
      { kind: 'search_source_finished', source: 'tracker', count: 2 },
      { kind: 'search_done', total: 3 },
    ]);
    await expect(searchDialog.locator('.fill-rate')).toContainText('75%');
    await expect(searchDialog).toContainText('1 gap');
    await expect(searchDialog).toContainText('2 sources');
    await expect(searchDialog).toContainText('pack with unverified contents');
    await expect(searchDialog.locator('.episode-list')).toContainText('Episode 4');
    await page.setViewportSize({ width: 390, height: 844 });
    const bounds = await searchDialog.boundingBox();
    expect(bounds!.width).toBeLessThanOrEqual(390);
    expect(await searchDialog.evaluate((node) => node.scrollWidth <= node.clientWidth)).toBe(true);
    await page.emulateMedia({ reducedMotion: 'reduce' });
    await searchDialog.locator('.episode-trigger').last().focus();
    await page.keyboard.press('Enter');
    await expect(searchDialog.locator('.episode-trigger').last()).toHaveAttribute(
      'aria-expanded',
      'true',
    );
    await searchDialog.getByRole('button', { name: 'Build season plan' }).click();
    const planDialog = page.getByRole('dialog', { name: 'Smart Grab', exact: true });
    await expect(planDialog).toContainText('Solo Leveling');
    await expect(planDialog).toContainText('67%');
    await expect(planDialog).toContainText('Incomplete set');
    await expect(planDialog).toContainText('2 releases');

    expect(observed404s).toEqual([]);
    diag.assertClean('03-tv-detail-edge-cases');
  });
});
