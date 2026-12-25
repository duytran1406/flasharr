import { bootstrapAuthenticatedContext, expect, test, waitForAppShellReady } from './fixtures';

test('Smart Search validates episode targets and recovers from a failed start', async ({
  flasharrServer,
  page,
  context,
}) => {
  await bootstrapAuthenticatedContext(flasharrServer, context);
  await page.addInitScript(() => {
    localStorage.setItem('flasharr.recentSearches.v1', '[null,{"kind":"episode","title":"Bad"}]');
  });
  const submissions: unknown[] = [];
  await page.route('**/api/searches', (route) => {
    submissions.push(route.request().postDataJSON());
    return route.fulfill({
      status: 422,
      json: { error: { code: 'invalid_input', message: 'No search source available' } },
    });
  });
  await page.goto(`${flasharrServer.baseURL}/search`);
  await waitForAppShellReady(page);
  const title = page.getByRole('textbox', { name: 'Title or release query' });
  const submit = page.getByRole('button', { name: 'Search', exact: true });
  const tabs = page.getByRole('tablist', { name: 'Release target' });
  const movie = tabs.getByRole('tab', { name: 'Movie' });
  // The route owns one visible, accessible h1; the shell title is transitional,
  // so assert the route heading by name instead of a global heading count.
  await expect(page.getByRole('heading', { name: 'Find a release', level: 1 })).toBeVisible();
  await expect(page.getByRole('region', { name: 'Find a release' })).toBeVisible();
  await expect(submit).toBeDisabled();
  await title.fill('   ');
  await expect(submit).toBeDisabled();
  await movie.press('ArrowRight');
  await expect(tabs.getByRole('tab', { name: 'TV season', selected: true })).toBeFocused();
  await page.keyboard.press('End');
  await expect(tabs.getByRole('tab', { name: 'Single episode', selected: true })).toBeFocused();
  await title.fill('  Night Train  ');
  const season = page.getByRole('spinbutton', { name: 'Season number' });
  await season.fill('0');
  await submit.click();
  await expect(season).toBeFocused();
  expect(submissions).toHaveLength(0);
  await season.fill('1');
  const episode = page.getByRole('spinbutton', { name: 'Episode number' });
  await episode.fill('0');
  await submit.click();
  await expect(episode).toBeFocused();
  expect(submissions).toHaveLength(0);
  await episode.fill('2');
  await submit.click();
  await expect(
    page.getByRole('alert').filter({ hasText: 'No search source available' }),
  ).toBeVisible();
  await expect(page.getByRole('progressbar', { name: 'Source responses' })).toHaveCount(0);
  expect(submissions).toMatchObject([
    {
      media: { type: 'series', title: 'Night Train' },
      target: { kind: 'episode', season: 1, episode: 2 },
    },
  ]);
  await expect(
    page.getByRole('heading', { name: 'Night Train · Season 1 · Episode 2' }),
  ).toBeVisible();
  await movie.click();
  await title.fill('A different draft');
  await page.getByRole('button', { name: 'Retry search' }).click();
  await expect.poll(() => submissions.length).toBe(2);
  expect(submissions[1]).toEqual(submissions[0]);
  await expect(title).toHaveValue('A different draft');
  await page.getByRole('button', { name: 'Clear results' }).click();
  await expect(title).toBeFocused();
  await page
    .getByRole('button', { name: 'Remove Night Train · S01E02 from recent searches' })
    .click();
  await expect(title).toBeFocused();
  await expect(page.getByRole('button', { name: /from recent searches/ })).toHaveCount(0);
});
