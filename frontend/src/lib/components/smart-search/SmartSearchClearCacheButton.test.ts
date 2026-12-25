import { render } from 'svelte/server';
import { expect, test } from 'vitest';
import SmartSearchClearCacheButton from './SmartSearchClearCacheButton.svelte';

test('renders Lucian #003 hold-to-clear-cache button with live status region', () => {
  const html = render(SmartSearchClearCacheButton, {
    props: { onClear() {} },
  }).body;
  expect(html).toContain('u003-btn');
  expect(html).toContain('type="button"');
  expect(html).toContain('Hold to clear cache');
  expect(html).toContain('role="status"');
  expect(html).toContain('aria-label="Hold to clear cache');
});

test('supports custom label and disabled state', () => {
  const html = render(SmartSearchClearCacheButton, {
    props: { onClear() {}, label: 'Clear cache', disabled: true },
  }).body;
  expect(html).toContain('Clear cache');
  expect(html).toMatch(/\bdisabled(?:\s|>|=)/);
});

test('supports square icon-only mode while preserving hold aria-label and status region', () => {
  const html = render(SmartSearchClearCacheButton, {
    props: { onClear() {}, iconOnly: true },
  }).body;
  expect(html).toContain('icon-only');
  expect(html).toContain('role="status"');
  expect(html).toContain('aria-label="Hold to clear cache');
  expect(html).not.toContain('<span>Hold to clear cache</span>');
});
