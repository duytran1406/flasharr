import {
	assertCyberDarkBackground,
	attachStrictDiagnostics,
	bootstrapAuthenticatedContext,
	expect,
	test,
	waitForAppShellReady,
} from './fixtures';

test.describe('06 · HolyArrs P0.1–P0.6 End-to-End & Cyber-Dark UI/UX Regression Suite', () => {
	test('verifies P0.1 seeding lifecycle persistence, P0.2 outbound alert channels, P0.3 1-click TRaSH sync, P0.4 System Doctor probes, P0.5 outside watchlists & HMAC .ics feed, P0.6 discover streaming/country filters, and UI/UX fixes', async ({
		page,
		context,
		flasharrServer,
	}) => {
		await bootstrapAuthenticatedContext(flasharrServer, context);
		const diag = attachStrictDiagnostics(page);

		// ─────────────────────────────────────────────────────────────────────────
		// 1. P0.4 Actionable System Doctor (`/settings?tab=general` & Dashboard `/`)
		// ─────────────────────────────────────────────────────────────────────────
		await page.goto(`${flasharrServer.baseURL}/settings?tab=general`);
		await waitForAppShellReady(page);
		await assertCyberDarkBackground(page, '/settings?tab=general');

		const doctorPanel = page.locator('.doctor-panel');
		await expect(doctorPanel).toBeVisible();
		await expect(doctorPanel).toContainText('ACTIONABLE SYSTEM DOCTOR');
		await expect(doctorPanel.locator('.u072-row').first()).toBeVisible();

		// Re-run probes interactively
		await doctorPanel.getByRole('button', { name: /Run Probes/i }).click();
		await expect(doctorPanel.locator('.u238-banner')).toBeVisible();

		// Verify surface radius hierarchy & unified Lucian #416 Settings header tab norm:
		// cards use 12px, sidebar stays flush 0px, .media-toggle track uses 8px, and .u416-th active pill uses 6px with non-zero width!
		const radii = await page.evaluate(() => {
			const card = document.querySelector('.doctor-panel');
			const sidebar = document.querySelector('.glass-sidebar');
			const toggle = document.querySelector('.page-header .media-toggle');
			const pill = document.querySelector('.page-header .u416-th');
			const pillRect = pill?.getBoundingClientRect();
			return {
				cardRadius: card ? getComputedStyle(card).borderTopLeftRadius : '',
				sidebarRadius: sidebar
					? getComputedStyle(sidebar).borderTopLeftRadius
					: '',
				toggleRadius: toggle
					? getComputedStyle(toggle).borderTopLeftRadius
					: '',
				pillRadius: pill ? getComputedStyle(pill).borderTopLeftRadius : '',
				pillWidth: pillRect ? pillRect.width : 0,
			};
		});
		expect(radii.cardRadius).toBe('12px');
		expect(radii.sidebarRadius).toBe('0px');
		expect(radii.toggleRadius).toBe('8px');
		expect(radii.pillRadius).toBe('6px');
		expect(radii.pillWidth).toBeGreaterThan(50);

		// ─────────────────────────────────────────────────────────────────────────
		// 2. P0.1 BitTorrent Seeding Lifecycle (`/settings?tab=download`)
		// ─────────────────────────────────────────────────────────────────────────
		await page.goto(`${flasharrServer.baseURL}/settings?tab=download`);
		await waitForAppShellReady(page);

		const ratioInput = page.locator('#b-dl-seed-ratio');
		const timeInput = page.locator('#b-dl-seed-time');
		const cleanupCheckbox = page.locator('#b-dl-seed-cleanup');

		await expect(ratioInput).toBeVisible();
		await expect(timeInput).toBeVisible();

		await ratioInput.fill('2.5');
		await timeInput.fill('180');
		if (!(await cleanupCheckbox.isChecked())) {
			await page.locator('label[for="b-dl-seed-cleanup"]').click();
		}

		await page.getByRole('button', { name: /APPLY ENGINE/i }).click();
		await expect(page.locator('.bento-download')).toContainText(/saved/i, {
			timeout: 10_000,
		});

		// Reload and confirm persistence in SQLite settings
		await page.reload();
		await waitForAppShellReady(page);
		await expect(page.locator('#b-dl-seed-ratio')).toHaveValue('2.5');
		await expect(page.locator('#b-dl-seed-time')).toHaveValue('180');
		await expect(page.locator('#b-dl-seed-cleanup')).toBeChecked();

		// ─────────────────────────────────────────────────────────────────────────
		// 3. P0.2 Outbound Push Notifications (`/settings?tab=integrations`)
		// ─────────────────────────────────────────────────────────────────────────
		await page.goto(`${flasharrServer.baseURL}/settings?tab=integrations`);
		await waitForAppShellReady(page);

		const alertsCard = page.locator('.alerts-card');
		await expect(alertsCard).toBeVisible();
		await expect(alertsCard).toContainText('OUTBOUND PUSH NOTIFICATIONS');
		await expect(alertsCard).toContainText('Discord Webhook');
		await expect(alertsCard).toContainText('Telegram Bot');
		await expect(alertsCard).toContainText('ntfy Push');
		await expect(alertsCard).toContainText('Generic JSON Webhook');

		// Open Add Generic JSON Webhook form via catalog button
		await alertsCard.getByRole('button', { name: /Add Generic/i }).click();
		const pluginDialog = page.getByRole('dialog', {
			name: /Add Generic JSON Webhook/i,
		});
		await expect(pluginDialog).toBeVisible();
		await pluginDialog
			.getByRole('textbox', { name: /^Name$/i })
			.fill('Home Assistant Ops');
		await pluginDialog
			.getByRole('textbox', { name: /Webhook Endpoint URL/i })
			.fill('https://example.com/flasharr-webhook');
		await pluginDialog.getByRole('button', { name: /^Add$/i }).click();

		await expect(alertsCard).toContainText('Home Assistant Ops');
		await expect(alertsCard).toContainText('1 CONFIGURED');

		// ─────────────────────────────────────────────────────────────────────────
		// 4. P0.3 1-Click TRaSH Guides Sync & P0.5 Outside Watchlists (`/arr/settings`)
		// ─────────────────────────────────────────────────────────────────────────
		await page.goto(`${flasharrServer.baseURL}/arr/settings`);
		await waitForAppShellReady(page);

		// Verify Lucian #040 sidebar highlight does NOT falsely mark Dashboard active on /arr/settings
		const dashboardActive = await page
			.locator('.glass-sidebar a[href="/"]')
			.getAttribute('aria-current');
		expect(dashboardActive).toBeNull();

		const trashCard = page.locator('.trash-card');
		await expect(trashCard).toBeVisible();
		await expect(trashCard).toContainText(
			'1-CLICK TRASH GUIDES CUSTOM-FORMAT SCORE SYNC',
		);
		await expect(trashCard.locator('.pack-tile').first()).toBeVisible();

		// Sync the first built-in TRaSH pack into the active quality profile
		await trashCard
			.locator('.pack-tile')
			.first()
			.getByRole('button', { name: /1-Click Sync Pack/i })
			.click();
		await expect(trashCard.locator('.rule-chip').first()).toBeVisible();

		// Register and remove an Outside Watchlist with encrypted Trakt Client ID (P0.5)
		const listsCard = page.locator('.lists-card');
		await expect(listsCard).toBeVisible();
		await listsCard.getByLabel('Watchlist label').fill('Trakt Cyberpunk');
		await listsCard.getByLabel('Watchlist provider').selectOption('trakt');
		await listsCard
			.getByLabel('Watchlist ID or URL')
			.fill('users/demo/lists/cyberpunk');
		await listsCard
			.getByLabel('Trakt Client ID')
			.fill('trakt-client-id-e2e-test');
		await listsCard.getByRole('button', { name: /Add Watchlist/i }).click();

		await expect(listsCard.locator('.list-row')).toContainText(
			'Trakt Cyberpunk',
		);
		await expect(listsCard.locator('.list-row')).toContainText('KEY SET');
		await expect(listsCard).toContainText('1 LISTS');

		await listsCard
			.locator('.list-row')
			.getByRole('button', { name: /Remove/i })
			.click();
		await expect(listsCard).toContainText('0 LISTS');

		// ─────────────────────────────────────────────────────────────────────────
		// 5. P0.5 Calendar Scoped HMAC `.ics` Feed (`/calendar`)
		// ─────────────────────────────────────────────────────────────────────────
		await page.goto(`${flasharrServer.baseURL}/calendar`);
		await waitForAppShellReady(page);

		await page.getByRole('button', { name: /Subscribe \.ics/i }).click();
		const icsDialog = page.getByRole('dialog', {
			name: /iCalendar subscription URL/i,
		});
		await expect(icsDialog).toBeVisible();

		const icsInput = icsDialog.getByLabel('Calendar .ics feed URL');
		await expect(icsInput).toHaveValue(/\/api\/discovery\/calendar\.ics\?token=/);
		const icsFeedUrl = await icsInput.inputValue();

		// Fetch the .ics feed WITHOUT any session cookies or API key header (just like Apple/Google Calendar!)
		const unauthRes = await fetch(icsFeedUrl);
		expect(unauthRes.status).toBe(200);
		expect(unauthRes.headers.get('content-type') ?? '').toContain(
			'text/calendar',
		);
		const icsText = await unauthRes.text();
		expect(icsText).toContain('BEGIN:VCALENDAR');
		expect(icsText).toContain(
			'PRODID:-//Flasharr//Cyber-Dark Media Schedule//EN',
		);
		expect(icsText).toContain('END:VCALENDAR');

		// Tampered HMAC token must be rejected with 401
		const tamperedRes = await fetch(`${icsFeedUrl}tampered`);
		expect(tamperedRes.status).toBe(401);

		// ─────────────────────────────────────────────────────────────────────────
		// 6. P0.6 Discover Streaming & Country Filters + Library UI/UX Regressions
		// ─────────────────────────────────────────────────────────────────────────
		await page.goto(`${flasharrServer.baseURL}/discover`);
		await waitForAppShellReady(page);

		const streamStrip = page.locator('.stream-strip');
		await expect(streamStrip).toBeVisible();
		await expect(streamStrip).toContainText('Netflix');
		await expect(streamStrip).toContainText('Apple TV+');
		const netflixChip = streamStrip.getByRole('button', { name: 'Netflix' });
		await netflixChip.click();
		await expect(netflixChip).toHaveAttribute('aria-pressed', 'true');
		const countrySelect = page.getByLabel('Filter by origin country');
		await expect(countrySelect).toBeVisible();
		await countrySelect.selectOption('VN');
		await expect(countrySelect).toHaveValue('VN');

		// Verify /library clean top chrome (no .ops-subnav clutter), real Sort options, & unclipped #426 digits
		await page.goto(`${flasharrServer.baseURL}/library`);
		await waitForAppShellReady(page);

		await expect(page.locator('.ops-subnav')).toHaveCount(0);
		const sortOptions = await page
			.locator('.library-page select option')
			.allTextContents();
		expect(sortOptions.join(' ')).toContain('Title');

		const odometerOverflow = await page.evaluate(() => {
			const strip = document.querySelector('.stats-strip');
			if (!strip) return false;
			return strip.scrollWidth > strip.clientWidth + 2;
		});
		expect(odometerOverflow).toBe(false);

		diag.assertClean('after completing HolyArrs P0.1–P0.6 & UI/UX E2E flow');
	});
});
