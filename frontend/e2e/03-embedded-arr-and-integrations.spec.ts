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
		const stepTitles = await priorityBanner
			.locator('.priority-step .step-title')
			.allTextContents();
		expect(stepTitles).toHaveLength(4);
		expect(stepTitles[0]).toContain('Fshare VIP');
		expect(stepTitles[1]).toContain('TorBox');
		expect(stepTitles[2]).toContain('Direct HTTP');
		expect(stepTitles[3]).toContain('Native BitTorrent');

		// Verify seeded `Vietnamese VIP Preferred` quality profile
		const qpSection = page.locator('.qp-card');
		await expect(qpSection).toContainText('Vietnamese VIP Preferred');

		// Register Movies root folder under Movies · Radarr-Lite scope
		await page
			.locator('#new-root-folder-input')
			.fill(flasharrServer.dirs.movies);
		await page.getByRole('button', { name: /ADD ROOT FOLDER/i }).click();
		await expect(page.locator('.root-list')).toContainText(
			flasharrServer.dirs.movies,
		);

		// Switch to TV Series · Sonarr-Lite scope and register TV root folder
		await page
			.getByRole('tab', { name: /TV Series · Sonarr-Lite/i })
			.click();
		await expect(
			page.getByRole('tab', { name: /TV Series · Sonarr-Lite/i }),
		).toHaveAttribute('aria-selected', 'true');
		await page.locator('#new-root-folder-input').fill(flasharrServer.dirs.tv);
		await page.getByRole('button', { name: /ADD ROOT FOLDER/i }).click();
		await expect(page.locator('.root-list')).toContainText(
			flasharrServer.dirs.tv,
		);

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
		await page.locator('#disk-scan-scope').selectOption('all');
		await page
			.getByRole('button', { name: /Scan Existing Disk Folders/i })
			.click();

		const scanReport = page.getByTestId('disk-scan-report');
		await expect(scanReport).toBeVisible({ timeout: 15_000 });

		const statMap = await scanReport
			.locator('.scan-stat')
			.evaluateAll((nodes) => {
				const out: Record<string, string> = {};
				for (const node of nodes) {
					const val =
						node.querySelector('.stat-val')?.textContent?.trim() ?? '';
					const lbl =
						node.querySelector('.stat-lbl')?.textContent?.trim() ?? '';
					if (lbl) out[lbl] = val;
				}
				return out;
			});

		expect(statMap['MOVIES ADOPTED']).toBe('1');
		expect(statMap['SERIES ADOPTED']).toBe('1');
		expect(statMap['EPISODES LINKED']).toBe('2');
		expect(statMap['FILES PROBED']).toBe('2');
		expect(Number(statMap['.VI / .EN SUBS LINKED'])).toBeGreaterThanOrEqual(1);

		// ─────────────────────────────────────────────────────────────────────────
		// 2. Library, Probed Media Tracks & Bazarr-Lite Modal
		//    (`/library`, `/movie/[id]`, `/library/series/[id]`)
		// ─────────────────────────────────────────────────────────────────────────
		await page.goto(`${flasharrServer.baseURL}/library`);
		await waitForAppShellReady(page);

		// Default TV tab shows adopted Severance (2022) series card
		await page
			.locator('.filter-bar .media-toggle button', { hasText: /^TV$/i })
			.click();
		const severanceCard = page
			.locator('.media-card', { hasText: 'Severance' })
			.first();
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
		await expect(page.locator('.detail-sidebar').last()).toContainText(
			'IN LIBRARY',
		);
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
		await expect(page.locator('body')).toContainText(
			'Invalid series identifier.',
		);
		page.off('response', record404);
		expect(tvDetail404s).toEqual([]);

		// Return to Library and switch to Movies tab to assert adopted Inception (2010) card renders
		await page.goto(`${flasharrServer.baseURL}/library`);
		await waitForAppShellReady(page);
		await page
			.locator('.filter-bar .media-toggle button', { hasText: /^Movies$/i })
			.click();
		const inceptionCard = page
			.locator('.media-card', { hasText: 'Inception' })
			.first();
		await expect(inceptionCard).toBeVisible();

		// Click into Inception detail page (`/movie/[id]`)
		await inceptionCard.click();
		await expect(page).toHaveURL(/\/movie\/\d+/);
		await expect(page.locator('h1.detail-title')).toHaveText('Inception');
		await expect(page.locator('.detail-sidebar')).toContainText('IN LIBRARY');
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
				? await fetch(`/api/library/series/${series.library_id}`).then((r) =>
						r.json(),
					)
				: null;
			const epFileId: number | null =
				seriesDetail?.episodes?.find(
					(ep: { file_id?: number | null }) =>
						typeof ep.file_id === 'number' && ep.file_id > 0,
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
		await movieTracksStrip
			.getByRole('button', { name: /Subtitles \(VI\/EN\)/i })
			.click();
		const movieSubDialog = page.getByRole('dialog', {
			name: /Subtitles manager for Inception/i,
		});
		await expect(movieSubDialog).toBeVisible();
		await expect(movieSubDialog).toContainText(
			'Probed Media Streams & Active Subtitles',
		);
		await expect(movieSubDialog).toContainText('2160p');
		await expect(movieSubDialog).toContainText('HEVC');
		await expect(movieSubDialog).toContainText('EN EMB');
		await movieSubDialog
			.getByRole('button', { name: 'Close subtitle manager' })
			.click();
		await expect(movieSubDialog).toHaveCount(0);

		// Navigate to Severance series detail page (`/library/series/[id]`)
		await page.goto(
			`${flasharrServer.baseURL}/library/series/${catalogIds.seriesLibraryId}`,
		);
		await waitForAppShellReady(page);
		await expect(page.locator('.hero-info h1')).toHaveText('Severance');
		await expect(page.locator('.episode-row')).toHaveCount(2);
		await expect(page.locator('.episode-list')).toContainText('S01E01');
		await expect(page.locator('.episode-list')).toContainText('S01E02');

		// Verify pure-Rust MediaProbe stream badges + `.vi.srt` sidecar + embedded `eng` on S01E01
		const ep1Tracks = page
			.locator('.episode-row')
			.first()
			.getByTestId('media-tracks-badges');
		await expect(ep1Tracks).toContainText('2160p');
		await expect(ep1Tracks).toContainText('HEVC');
		await expect(ep1Tracks).toContainText('VI .srt');
		await expect(ep1Tracks).toContainText('EN EMB');

		// Open interactive Bazarr-lite Subtitles (VI/EN) modal on Severance S01E01
		await ep1Tracks
			.getByRole('button', { name: /Subtitles \(VI\/EN\)/i })
			.click();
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
		await expect(
			seriesSubDialog.getByRole('button', { name: /Search Subtitles/i }),
		).toBeEnabled();
		await seriesSubDialog
			.getByRole('button', { name: 'Close subtitle manager' })
			.click();
		await expect(seriesSubDialog).toHaveCount(0);

		// ─────────────────────────────────────────────────────────────────────────
		// 3. Automation Tasks (`/arr/tasks`)
		// ─────────────────────────────────────────────────────────────────────────
		await page.goto(`${flasharrServer.baseURL}/arr/tasks`);
		await waitForAppShellReady(page);
		await expect(page.locator('.ops-deck')).toContainText('5 Supervised Jobs');

		const rescanRow = page.locator('tbody tr', {
			hasText: 'Library Disk Rescan',
		});
		await expect(rescanRow).toBeVisible();

		const runTaskResponsePromise = page.waitForResponse(
			(res) =>
				res.url().includes('/api/arr/tasks/run') &&
				res.request().method() === 'POST',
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
				res.url().includes('/api/catalog/sources/import') &&
				res.request().method() === 'POST',
			{ timeout: 60_000 },
		);
		await sourcesPanel
			.getByRole('button', { name: /LOAD BUNDLED FSHARE FOLDER LIST/i })
			.click();
		const importRes = await importResponsePromise;
		expect(importRes.status()).toBe(200);
		await expect(sourcesPanel.locator('.catalog-feedback.success')).toBeVisible(
			{ timeout: 60_000 },
		);

		const foldersStatText =
			(await sourcesPanel
				.locator('.stats-strip .stat-cell')
				.first()
				.locator('.stat-value')
				.textContent()) ?? '0';
		const importedFolderCount = Number.parseInt(
			foldersStatText.replace(/[^0-9]/g, ''),
			10,
		);
		expect(importedFolderCount).toBeGreaterThan(6000);

		// ─────────────────────────────────────────────────────────────────────────
		// 5. Zero-Prowlarr Public Trackers (`Settings -> Integrations`)
		// ─────────────────────────────────────────────────────────────────────────
		await page.goto(`${flasharrServer.baseURL}/settings?tab=integrations`);
		await waitForAppShellReady(page);
		const integrationsPanel = page.locator('#settings-tabpanel-integrations');
		await expect(integrationsPanel).toBeVisible();

		const nyaaCard = integrationsPanel
			.locator('.plugin-card', {
				has: page.locator('h4', { hasText: /^Nyaa$/i }),
			})
			.first();
		await expect(nyaaCard).toBeVisible();
		await nyaaCard
			.getByRole('button', { name: /Quick Enable Default/i })
			.click();
		await expect(nyaaCard).toContainText('1 INSTANCE');
		await expect(nyaaCard.locator('.instance-row')).toContainText('Nyaa');

		// ─────────────────────────────────────────────────────────────────────────
		// 6. M10 Authentication Status (`Settings -> General`)
		// ─────────────────────────────────────────────────────────────────────────
		await page.goto(`${flasharrServer.baseURL}/settings?tab=general`);
		await waitForAppShellReady(page);
		const generalPanel = page.locator('#settings-tabpanel-general');
		await expect(generalPanel).toBeVisible();
		await expect(generalPanel).toContainText(
			'AUTHENTICATION & TRUSTED REVERSE-PROXY SSO',
		);
		await expect(generalPanel).toContainText('MODE: BUILTIN');
		await expect(generalPanel).toContainText('LOCAL SESSION');
		await expect(generalPanel).toContainText('SET · HASHED');

		// ─────────────────────────────────────────────────────────────────────────
		// 7. Radarr / Sonarr Importer Form (`Settings -> Migration & Scan`)
		// ─────────────────────────────────────────────────────────────────────────
		await page.goto(`${flasharrServer.baseURL}/settings?tab=migration`);
		await waitForAppShellReady(page);
		const migrationPanel = page.locator('#settings-tabpanel-migration');
		await expect(migrationPanel).toBeVisible();
		await expect(migrationPanel).toContainText(
			'1-CLICK IMPORT FROM LEGACY SONARR / RADARR',
		);
		await expect(
			migrationPanel.getByRole('radio', { name: /Radarr \(Movies\)/i }),
		).toBeVisible();
		await expect(
			migrationPanel.getByRole('radio', { name: /Sonarr \(TV Series\)/i }),
		).toBeVisible();
		await expect(migrationPanel.locator('#arr-migrate-url')).toBeVisible();
		await expect(migrationPanel.locator('#arr-migrate-apikey')).toBeVisible();
		await expect(
			migrationPanel.getByRole('button', { name: /Preview Migration/i }),
		).toBeVisible();
		await expect(
			migrationPanel.getByRole('button', {
				name: /Import into Flasharr Embedded Library/i,
			}),
		).toBeVisible();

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
		await expect(
			logsPanel.locator('.storage-strip [role="progressbar"]'),
		).toHaveCount(3);
		await expect(logsPanel.locator('.storage-strip')).toContainText('MOUNTED');

		// Verify live log entries from the server ring buffer
		await expect(logsPanel.locator('#server-logs-heading')).toHaveText(
			'SERVER LOGS',
		);
		await expect
			.poll(async () => logsPanel.locator('.log-row').count(), {
				timeout: 10_000,
			})
			.toBeGreaterThan(0);

		diag.assertClean('03-embedded-arr-and-integrations');
	});
});
