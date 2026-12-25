import {
  assertCyberDarkBackground,
  attachStrictDiagnostics,
  dismissAccountWarningIfPresent,
  E2E_ADMIN_PASSWORD,
  E2E_ADMIN_USERNAME,
  expect,
  test,
  waitForAppShellReady,
} from './fixtures';

test.describe('01 · Fresh Onboarding, Setup Wizard & Session Security', () => {
  test('boots into AuthGate, shows one-time API key, completes /setup without redirect loops, persists reload, and rejects cleared session', async ({
    page,
    flasharrServer,
  }) => {
    const diag = attachStrictDiagnostics(page);

    // 1. Fresh server boots into AuthGate (Create administrator)
    await page.goto(flasharrServer.baseURL);
    await expect(page.getByRole('heading', { name: 'Create administrator' })).toBeVisible();
    await expect(page.getByText('Create the Flasharr administrator account.')).toBeVisible();
    await assertCyberDarkBackground(page, 'AuthGate (Create administrator)');

    await page.locator('input[name="username"]').fill(E2E_ADMIN_USERNAME);
    await page.locator('input[name="password"]').fill(E2E_ADMIN_PASSWORD);
    await page.getByRole('button', { name: 'Create administrator' }).click();

    // 2. Verifies one-time API key panel before entering the app
    await expect(page.getByRole('heading', { name: 'Administrator created' })).toBeVisible();
    await expect(page.locator('.gate .panel')).toContainText(`Signed in as ${E2E_ADMIN_USERNAME}`);
    await expect(page.getByText('API key for Sonarr and Radarr')).toBeVisible();
    await expect(page.getByText('It will not be shown again', { exact: false })).toBeVisible();

    const oneTimeKey = ((await page.locator('.secret code').textContent()) ?? '').trim();
    expect(oneTimeKey.length).toBeGreaterThanOrEqual(24);

    await page.getByRole('button', { name: 'Continue to Flasharr' }).click();

    // 3. Proceeds automatically through IntroOverlay into /setup wizard
    await expect(page).toHaveURL(/\/setup(?:\?.*)?$/, { timeout: 25_000 });
    await expect(page.locator('.setup-viewport.visible')).toBeVisible({
      timeout: 15_000,
    });
    await expect(page.getByRole('heading', { name: 'Configure Flasharr' })).toBeVisible();
    await dismissAccountWarningIfPresent(page);
    await assertCyberDarkBackground(page, '/setup Step 0 (Welcome)');

    // Step 0 -> Step 1 (Fshare VIP)
    await page.getByRole('button', { name: /BEGIN SETUP/i }).click();
    await expect(page.getByRole('heading', { name: 'Fshare VIP Account' })).toBeVisible();
    await page.getByRole('button', { name: /SKIP FSHARE/i }).click();

    // Step 2 (Download & Library Roots)
    await expect(page.getByRole('heading', { name: /Download & Library Roots/i })).toBeVisible();
    await page.locator('#setup-download-root').fill(flasharrServer.dirs.downloads);
    await page.locator('#setup-movies-root').fill(flasharrServer.dirs.movies);
    await page.locator('#setup-series-root').fill(flasharrServer.dirs.tv);
    await page.locator('#setup-link-kind').selectOption('hardlink');
    await page.getByRole('button', { name: /^CONTINUE/i }).click();

    // Step 3 (Optional Debrid & Metadata Providers)
    await expect(
      page.getByRole('heading', {
        name: /Optional Debrid & Metadata Providers/i,
      }),
    ).toBeVisible();
    await page.getByRole('button', { name: /^CONTINUE/i }).click();

    // Step 4 (Optional Import & Existing Library Scan)
    await expect(
      page.getByRole('heading', {
        name: /Import & Existing Library Scan/i,
      }),
    ).toBeVisible();
    await page.getByRole('button', { name: /Skip Step/i }).click();

    // Step 5 (Review & Save Configuration)
    await expect(page.getByRole('heading', { name: /Review & Save Configuration/i })).toBeVisible();
    const reviewStack = page.locator('.review-stack');
    await expect(reviewStack).toContainText(flasharrServer.dirs.downloads);
    await expect(reviewStack).toContainText(`Movies root: ${flasharrServer.dirs.movies}`);
    await expect(reviewStack).toContainText(`Series root: ${flasharrServer.dirs.tv}`);
    await expect(reviewStack).toContainText('Placement mode: hardlink');

    // Track frame navigations after clicking COMPLETE SETUP to guarantee zero redirect loops
    const postCompletePaths: string[] = [];
    const onNavigated = (frame: import('@playwright/test').Frame) => {
      if (frame === page.mainFrame()) {
        try {
          postCompletePaths.push(new URL(frame.url()).pathname);
        } catch {
          // Ignore non-HTTP intermediate frame URLs
        }
      }
    };
    page.on('framenavigated', onNavigated);

    await page.getByRole('button', { name: /COMPLETE SETUP/i }).click();

    // 4. Lands cleanly on `/` Dashboard with zero redirect loops
    await expect(page).toHaveURL(`${flasharrServer.baseURL}/`, {
      timeout: 15_000,
    });
    await waitForAppShellReady(page);
    await expect(page.locator('.dashboard-page')).toBeVisible();

    // Dismiss optional non-VIP account warning modal if it appears
    await dismissAccountWarningIfPresent(page);

    // Hold briefly and assert the router never bounces back to /setup
    await page.waitForTimeout(800);
    page.off('framenavigated', onNavigated);
    expect(new URL(page.url()).pathname).toBe('/');
    expect(
      postCompletePaths.filter((p) => p.startsWith('/setup')),
      `Expected zero redirect bounces back to /setup, saw: ${postCompletePaths.join(' -> ')}`,
    ).toEqual([]);

    // 5. Verifies session persistence across full page reload
    await page.reload();
    await waitForAppShellReady(page);
    await expect(page.locator('.dashboard-page')).toBeVisible();
    await expect(page.getByRole('heading', { name: 'Sign in' })).toHaveCount(0);

    const persistedSettings = await page.evaluate(async () => {
      const [meRes, libRes] = await Promise.all([
        fetch('/api/auth/me'),
        fetch('/api/settings/library'),
      ]);
      return {
        meStatus: meRes.status,
        me: await meRes.json(),
        libStatus: libRes.status,
        lib: await libRes.json(),
      };
    });
    expect(persistedSettings.meStatus).toBe(200);
    expect(persistedSettings.me.user.username).toBe(E2E_ADMIN_USERNAME);
    expect(persistedSettings.libStatus).toBe(200);
    expect(persistedSettings.lib.movies_root).toBe(flasharrServer.dirs.movies);
    expect(persistedSettings.lib.series_root).toBe(flasharrServer.dirs.tv);
    expect(persistedSettings.lib.link_kind).toBe('hardlink');

    // 6. Clearing session cookie rejects protected API requests (401) and restores AuthGate
    await diag.withExpectedUnauthorized(async () => {
      await page.context().clearCookies();

      const rejected = await page
        .context()
        .request.get(`${flasharrServer.baseURL}/api/settings/downloads`);
      expect(rejected.status()).toBe(401);
      const rejectedBody = await rejected.json();
      expect(rejectedBody?.error?.code).toBe('session_required');

      await page.goto(flasharrServer.baseURL);
      await expect(page.getByRole('heading', { name: 'Sign in' })).toBeVisible();
    });

    diag.assertClean('01-onboarding-and-auth');
  });
});

test('Keyboard setup keeps focus and progress aligned when going back under reduced motion', async ({
  flasharrServer,
  page,
}) => {
  await page.emulateMedia({ reducedMotion: 'reduce' });
  await page.goto(flasharrServer.baseURL);
  const password = page.locator('input[name="password"]');
  await page.getByLabel('Username').fill(E2E_ADMIN_USERNAME);
  await password.fill(E2E_ADMIN_PASSWORD);
  await page.getByRole('button', { name: 'Show password' }).press('Space');
  await expect(password).toHaveAttribute('type', 'text');
  await page.getByRole('button', { name: 'Hide password' }).press('Space');
  await expect(password).toHaveAttribute('type', 'password');
  await password.press('Enter');
  await page.getByRole('button', { name: 'Continue to Flasharr' }).press('Enter');
  await page.getByRole('button', { name: 'Begin setup' }).press('Enter');
  const account = page.getByRole('heading', { name: /Fshare VIP account/i });
  await expect(account).toBeFocused();
  const email = page.getByLabel('Email address');
  await email.fill('bad-input');
  const next = page.getByRole('button', { name: 'Continue' });
  await next.press('Enter');
  await expect(email).toBeFocused();
  await expect(email).toHaveAccessibleDescription(/Enter a valid email/);
  await page.getByRole('button', { name: 'Skip Fshare' }).press('Enter');
  await expect(page.getByRole('heading', { name: /Download & library roots/i })).toBeFocused();
  const root = page.locator('#setup-download-root');
  await root.fill('relative');
  await next.press('Enter');
  await expect(root).toBeFocused();
  await expect(root).toHaveAccessibleDescription(/absolute path/);
  await root.fill(flasharrServer.dirs.downloads);
  await expect(root).toHaveAttribute('aria-invalid', 'false');
  await expect(page.locator('#setup-link-kind option')).toHaveText([
    /Hardlink/,
    /Move/,
    /Copy/,
    /Symlink/,
  ]);
  const step = page.getByRole('button', { name: /Step 2, Fshare VIP/i });
  await step.press('Enter');
  await expect(step).toHaveAttribute('aria-current', 'step');
  await expect(account).toBeFocused();
  await expect(page.locator('.u042-pane')).toHaveCSS('animation-name', 'none');
  await page.keyboard.press('Tab');
  await expect(page.getByLabel('Email address')).toBeFocused();

  await page.goto(`${flasharrServer.baseURL}/setup?reconfigure=1&step=3`);
  await expect(page.getByRole('button', { name: /Step 4, Providers/i })).toHaveAttribute(
    'aria-current',
    'step',
  );
  const review = page.getByRole('button', { name: /Step 6, Review/i });
  await expect(review).toBeEnabled();
  const torbox = page.getByRole('switch', { name: 'Enable TorBox' });
  await torbox.press('Space');
  await next.press('Enter');
  const key = page.getByLabel('TorBox API key');
  await expect(key).toBeFocused();
  await expect(key).toHaveAccessibleDescription(/Enter a TorBox API key/);
  await torbox.press('Space');
  await expect(page.getByRole('alert')).toHaveCount(0);
  await torbox.press('Space');
  await key.fill('test-key');
  const result = Promise.withResolvers<void>();
  await page.route('**/api/plugins/torbox/test', async (route) => {
    await result.promise;
    await route.fulfill({ json: { healthy: false, message: 'Invalid test key' } });
  });
  await next.press('Enter');
  try {
    await expect(review).toBeDisabled();
    await expect(key).toBeDisabled();
    await expect(torbox).toBeDisabled();
  } finally {
    result.resolve();
  }
  await expect(key).toBeFocused();
  await expect(key).toHaveAccessibleDescription('Invalid test key');
  await page.getByRole('button', { name: 'Skip providers' }).press('Enter');
  await review.press('Enter');
  await expect(page.locator('.review-stack')).toContainText('None enabled');
  await expect(page.locator('.review-stack')).not.toContainText('Could not save configuration');
});
