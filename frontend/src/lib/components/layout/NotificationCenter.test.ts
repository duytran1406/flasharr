import { render } from 'svelte/server';
import { describe, expect, it, vi } from 'vitest';
import NotificationCenterSource from './NotificationCenter.svelte?raw';
import NotificationCenter from './NotificationCenter.svelte';
import { createToastStore } from '$lib/stores/toasts';

describe('NotificationCenter (Lucian #072)', () => {
  it('keeps the Lucian #072 MIT attribution comment and dark-only styling', () => {
    expect(NotificationCenterSource.split('\n')[0]).toBe(
      '<!-- Lucian UX/UI Prompt #072 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#072 -->',
    );
    expect(NotificationCenterSource).not.toMatch(/prefers-color-scheme\s*:\s*light/i);
    expect(NotificationCenterSource).not.toMatch(/\[data-theme=['"]?light['"]?\]/i);
    expect(NotificationCenterSource).not.toMatch(/light-dark\(/i);
    expect(NotificationCenterSource).toContain('class="u072 u072-panel"');
  });

  it('renders empty caught-up state and trigger button via SSR', () => {
    const store = createToastStore();
    const { body } = render(NotificationCenter, { props: { store, panelId: 'test-notif' } });

    expect(body).toContain('popovertarget="test-notif"');
    expect(body).toContain('aria-label="Notifications"');
    expect(body).toContain('No notifications yet');
    expect(body).toContain('id="test-notif"');
  });

  it('renders alert entries with unread count, action button, and collapsible details', () => {
    const store = createToastStore();
    store.success('Dune — 4 releases ready. Click to view results.', {
      title: 'Smart Search complete',
      actionLabel: 'View results',
      details: 'Target: Dune\nReleases: 4\nSession: s-1',
      duration: null,
      onClick: vi.fn(),
    });

    const { body } = render(NotificationCenter, { props: { store, panelId: 'test-notif-2' } });
    expect(body).toContain('Notifications (1 unread)');
    expect(body).toContain('1 alert');
    expect(body).toContain('Smart Search complete');
    expect(body).toContain('View results');
    expect(body).toContain('Details');
    expect(body).toContain('Session: s-1');
  });

  it('supports trigger-only and panel-only split rendering for mobile popover visibility', () => {
    const store = createToastStore();
    store.info('Background search running', { title: 'Smart Search running', duration: null });

    const triggerOnly = render(NotificationCenter, {
      props: { store, panelId: 'split-notif', mode: 'trigger' },
    }).body;
    expect(triggerOnly).toContain('popovertarget="split-notif"');
    expect(triggerOnly).not.toContain('id="split-notif"');

    const panelOnly = render(NotificationCenter, {
      props: { store, panelId: 'split-notif', mode: 'panel' },
    }).body;
    expect(panelOnly).toContain('id="split-notif"');
    expect(panelOnly).not.toContain('popovertarget="split-notif"');
  });

  it('renders status pill and href link for tracked background jobs', () => {
    const store = createToastStore();
    store.info('Bluey S03E01 is running on Dubarr.', {
      title: 'Vietnamese Dubbing running',
      status: 'TTS Synth',
      href: '/dubbing?job=j-42',
      actionLabel: 'Track in Dubbing',
      duration: null,
    });

    const { body } = render(NotificationCenter, { props: { store, panelId: 'dub-notif' } });
    expect(body).toContain('TTS Synth');
    expect(body).toContain('href="/dubbing?job=j-42"');
    expect(body).toContain('Track in Dubbing');
  });
});
