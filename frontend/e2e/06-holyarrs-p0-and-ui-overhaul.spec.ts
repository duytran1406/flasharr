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
    await expect(
      doctorPanel.getByRole('heading', { name: 'System Doctor', exact: true }),
    ).toBeVisible();
    await expect(doctorPanel.locator('.u072-row').first()).toBeVisible();

    // Re-run probes interactively
    await doctorPanel.getByRole('button', { name: /Run Probes/i }).click();
    await expect(doctorPanel.locator('.u238-banner')).toBeVisible();

    const bevel = await page.evaluate(() => CSS.supports('corner-shape', 'bevel'));
    await expect(doctorPanel).toHaveCSS('border-radius', bevel ? '8px' : '0px');
    if (bevel) await expect(doctorPanel).toHaveCSS('corner-shape', 'bevel');

    // The square, solid underline must fit inside the scrolling tablist, not just exist.
    const tabs = page.getByRole('tablist', { name: 'Settings sections' });
    const marker = tabs.locator('.u416-th');
    for (const surface of [page.locator('.glass-sidebar'), tabs, marker]) {
      await expect(surface).toHaveCSS('border-radius', '0px');
    }
    await expect(marker).toBeVisible();
    await expect(marker).toHaveCSS('height', '2px');
    await expect(marker).toHaveCSS('background-color', 'rgb(0, 243, 255)');
    await expect(marker).toHaveCSS('opacity', '1');
    const active = tabs.getByRole('tab', { selected: true });
    const assertMarkerAligned = async () => {
      await expect(marker).toBeInViewport({ ratio: 1 });
      const tab = await active.boundingBox();
      const line = await marker.boundingBox();
      expect(line!.width).toBeGreaterThan(50);
      expect(Math.abs(line!.width - tab!.width)).toBeLessThanOrEqual(1);
      expect(Math.abs(line!.x - tab!.x)).toBeLessThanOrEqual(1);
    };
    await assertMarkerAligned();

    // Lucian #416: reverse the traveling underline; the selected tab keeps keyboard focus.
    await active.press('End');
    await expect(active).toHaveAccessibleName('Logs');
    await expect(active).toBeFocused();
    await expect(page.locator('#settings-tabpanel-logs')).toBeVisible();
    await expect(marker).toHaveCSS('transition-duration', '0.62s, 0.38s');
    await page.keyboard.press('ArrowRight');
    await expect(active).toHaveAccessibleName('General');
    await expect(active).toBeFocused();
    await expect(page.locator('#settings-tabpanel-general')).toBeVisible();
    await expect(marker).toHaveCSS('transition-duration', '0.38s, 0.62s');
    await expect.poll(() => marker.evaluate((el) => el.getAnimations().length)).toBe(0);
    await assertMarkerAligned();

    // ─────────────────────────────────────────────────────────────────────────
    // 2. P0.1 BitTorrent Seeding Lifecycle (`/settings?tab=download`)
    // ─────────────────────────────────────────────────────────────────────────
    await page.goto(`${flasharrServer.baseURL}/settings?tab=download`);
    await waitForAppShellReady(page);

    const openSeedingModal = async () => {
      await page.getByRole('button', { name: /Configure BitTorrent & Seeding Engine/i }).click();
      await expect(page.locator('#b-dl-seed-ratio')).toBeVisible();
    };
    await openSeedingModal();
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
    // Modal closes on success and the engine tile summarises the new seeding rules.
    await expect(page.locator('#b-dl-seed-ratio')).toHaveCount(0, { timeout: 10_000 });
    await expect(page.locator('.bento-download')).toContainText('2.5', { timeout: 10_000 });
    await expect(page.locator('.bento-download')).toContainText('180');

    // Reload and confirm persistence in SQLite settings
    await page.reload();
    await waitForAppShellReady(page);
    await openSeedingModal();
    await expect(page.locator('#b-dl-seed-ratio')).toHaveValue('2.5');
    await expect(page.locator('#b-dl-seed-time')).toHaveValue('180');
    await expect(page.locator('#b-dl-seed-cleanup')).toBeChecked();

    // ─────────────────────────────────────────────────────────────────────────
    // 3. P0.2 Outbound Push Notifications (`/settings?tab=integrations`)
    // ─────────────────────────────────────────────────────────────────────────
    await page.goto(`${flasharrServer.baseURL}/settings?tab=integrations`);
    await waitForAppShellReady(page);

    const alertsCard = page.getByRole('region', { name: /Outbound Push Notifications/i });
    await expect(alertsCard).toBeVisible();
    await expect(alertsCard).toContainText(/0 configured/i);

    // Open the channel picker and verify all four outbound channel types are offered
    await alertsCard.getByRole('button', { name: 'Add Notification Connection' }).click();
    const picker = page.getByRole('dialog', { name: /Add Notification Connection/i });
    await expect(picker).toBeVisible();
    await expect(picker).toContainText('Discord Webhook');
    await expect(picker).toContainText('Telegram Bot');
    await expect(picker).toContainText('ntfy Push');
    await expect(picker).toContainText('Generic JSON Webhook');
    await picker.getByRole('button', { name: /Generic JSON Webhook/i }).click();
    const pluginDialog = page.getByRole('dialog', {
      name: /Add Generic JSON Webhook/i,
    });
    await expect(pluginDialog).toBeVisible();
    await pluginDialog.getByRole('textbox', { name: /^Name$/i }).fill('Home Assistant Ops');
    await pluginDialog
      .getByRole('textbox', { name: /Webhook Endpoint URL/i })
      .fill('https://example.com/flasharr-webhook');
    await pluginDialog.getByRole('button', { name: /^Save$/i }).click();

    await expect(alertsCard).toContainText('Home Assistant Ops');
    await expect(alertsCard).toContainText(/1 configured/i);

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

    const trashCard = page.getByRole('group', { name: /TRaSH Guides custom format packs/i });
    await expect(trashCard).toBeVisible();
    await expect(
      page.getByRole('heading', { name: /TRaSH Guides & Custom Format Sync/i }),
    ).toBeVisible();
    await expect(trashCard).toContainText(/Sync pack/i);

    // Open the first built-in TRaSH pack tile -> 1-Click Sync dialog
    await trashCard.locator('button.arr-tile').first().click();
    const trashDialog = page.getByRole('dialog', { name: /TRaSH Guides/i });
    await expect(trashDialog).toBeVisible();
    await expect(trashDialog.locator('.pack-tile').first()).toBeVisible();

    // Sync the first built-in TRaSH pack into the active quality profile
    await trashDialog
      .locator('.pack-tile')
      .first()
      .getByRole('button', { name: /1-Click Sync Pack/i })
      .click();
    await expect(trashDialog.locator('.rule-chip').first()).toBeVisible();
    await trashDialog.getByRole('button', { name: /Close TRaSH Guides sync dialog/i }).click();
    await expect(trashDialog).toHaveCount(0);

    // Register and remove an Outside Watchlist with encrypted Trakt Client ID (P0.5)
    const listsCard = page.getByRole('list', { name: /Configured import lists/i });
    await expect(listsCard).toBeVisible();
    await page.getByRole('button', { name: /Add import list/i }).click();
    const listDialog = page.getByRole('dialog', { name: /Add Import List/i });
    await expect(listDialog).toBeVisible();
    await listDialog.getByRole('radio', { name: /Trakt/i }).click();
    await listDialog.getByLabel('Watchlist label').fill('Trakt Cyberpunk');
    await listDialog.getByLabel('Watchlist ID or URL').fill('users/demo/lists/cyberpunk');
    await listDialog.getByLabel('Trakt Client ID').fill('trakt-client-id-e2e-test');
    await listDialog.getByRole('button', { name: /^Save$/i }).click();
    await expect(listDialog).toHaveCount(0);

    const listRow = listsCard.getByRole('listitem').filter({ hasText: 'Trakt Cyberpunk' });
    await expect(listRow).toHaveCount(1);
    await expect(listRow).toContainText(/Key set/i);

    await listRow.getByRole('button', { name: /Edit import list Trakt Cyberpunk/i }).click();
    const editDialog = page.getByRole('dialog', { name: /Edit Import List/i });
    await editDialog.getByRole('button', { name: /^Delete$/i }).click();
    await editDialog.getByRole('button', { name: /Confirm Delete/i }).click();
    await expect(editDialog).toHaveCount(0);
    await expect(
      listsCard.getByRole('listitem').filter({ hasText: 'Trakt Cyberpunk' }),
    ).toHaveCount(0);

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
    expect(unauthRes.headers.get('content-type') ?? '').toContain('text/calendar');
    const icsText = await unauthRes.text();
    expect(icsText).toContain('BEGIN:VCALENDAR');
    expect(icsText).toContain('PRODID:-//Flasharr//Cyber-Dark Media Schedule//EN');
    expect(icsText).toContain('END:VCALENDAR');

    // Tampered HMAC token must be rejected with 401
    const tamperedRes = await fetch(`${icsFeedUrl}tampered`);
    expect(tamperedRes.status).toBe(401);

    // ─────────────────────────────────────────────────────────────────────────
    // 6. P0.6 Inline Filter-Bar Publisher & Region Dropdowns on Discover AND Library
    // ─────────────────────────────────────────────────────────────────────────
    await page.goto(`${flasharrServer.baseURL}/discover`);
    await waitForAppShellReady(page);

    // Verify legacy .stream-strip is gone and Publisher + Region sit inside .filter-bar
    await expect(page.locator('.stream-strip')).toHaveCount(0);
    const discoverBar = page.locator('.filter-bar');
    const publisherTrigger = discoverBar.getByRole('button', {
      name: /^Publisher$/i,
    });
    await expect(publisherTrigger).toBeVisible();
    await publisherTrigger.click();

    const publisherPopover = page.locator('.publisher-dropdown');
    await expect(publisherPopover).toBeVisible();
    await expect(publisherPopover).toContainText('Netflix');
    await expect(publisherPopover).toContainText('Apple TV+');
    const netflixOpt = publisherPopover.getByRole('button', {
      name: 'Netflix',
    });
    await netflixOpt.click();
    await expect(netflixOpt).toHaveAttribute('aria-pressed', 'true');
    await expect(
      discoverBar.locator('button.filter-btn.active', { hasText: 'Netflix' }),
    ).toBeVisible();

    const regionTrigger = discoverBar.getByRole('button', {
      name: /^Region$/i,
    });
    await expect(regionTrigger).toBeVisible();
    await regionTrigger.click();
    const regionPopover = page.locator('.region-dropdown');
    await expect(regionPopover).toBeVisible();
    await regionPopover.getByRole('button', { name: /Vietnam \(VN\)/i }).click();
    await expect(
      discoverBar.locator('button.filter-btn.active', { hasText: 'Vietnam (VN)' }),
    ).toBeVisible();

    // Verify /library ALSO has Publisher & Region dropdowns in .filter-bar + clean top chrome
    await page.goto(`${flasharrServer.baseURL}/library`);
    await waitForAppShellReady(page);

    await expect(page.locator('.ops-subnav')).toHaveCount(0);
    await expect(page.locator('.stream-strip')).toHaveCount(0);
    const libraryBar = page.locator('.library-page .filter-bar');
    const libPublisherBtn = libraryBar.getByRole('button', {
      name: /^Publisher$/i,
    });
    const libRegionBtn = libraryBar.getByRole('button', {
      name: /^Region$/i,
    });
    await expect(libPublisherBtn).toBeVisible();
    await expect(libRegionBtn).toBeVisible();

    await libPublisherBtn.click();
    await expect(page.locator('.publisher-dropdown')).toContainText('Netflix');
    await libRegionBtn.click();
    await expect(page.locator('.region-dropdown')).toContainText('Vietnam (VN)');
    await page.keyboard.press('Escape');

    const sortOptions = await page.locator('.library-page select option').allTextContents();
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
