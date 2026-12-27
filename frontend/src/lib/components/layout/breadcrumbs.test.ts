import { describe, expect, it } from 'vitest';
import { render } from 'svelte/server';
import { buildHeaderBreadcrumbs } from './breadcrumbs';
import pageHeaderSrc from './PageHeader.svelte?raw';
import SettingsMobileTabs from '$lib/components/settings/SettingsMobileTabs.svelte';
import settingsTabsBarSrc from '$lib/components/settings/SettingsMobileTabs.svelte?raw';
import type { SettingsTabId } from '$lib/components/settings/settingsTabs';

describe('buildHeaderBreadcrumbs', () => {
  it('builds 2-step dashboard and top-level trails', () => {
    expect(
      buildHeaderBreadcrumbs('/', { kind: 'title', icon: 'dashboard', title: 'Dashboard' }),
    ).toEqual([
      { label: 'Home', href: '/', isHome: true },
      { label: 'Dashboard' },
    ]);
    expect(
      buildHeaderBreadcrumbs('/discover', { kind: 'title', icon: 'explore', title: 'Discover' }),
    ).toEqual([
      { label: 'Home', href: '/', isHome: true },
      { label: 'Discover' },
    ]);
    expect(
      buildHeaderBreadcrumbs('/downloads', { kind: 'title', icon: 'download', title: 'Downloads' }),
    ).toEqual([
      { label: 'Home', href: '/', isHome: true },
      { label: 'Downloads' },
    ]);
  });

  it('builds 4-step trails for Library Management with real tab links', () => {
    expect(
      buildHeaderBreadcrumbs('/library/series/42', {
        kind: 'title',
        icon: 'tv',
        title: 'Severance',
        backHref: '/library?tab=tv',
      }),
    ).toEqual([
      { label: 'Home', href: '/', isHome: true },
      { label: 'Library', href: '/library' },
      { label: 'Series', href: '/library?tab=tv' },
      { label: 'Severance' },
    ]);

    expect(
      buildHeaderBreadcrumbs('/library/movie/99', {
        kind: 'title',
        icon: 'movie',
        title: 'Dune',
        backHref: '/library?tab=movies',
      }),
    ).toEqual([
      { label: 'Home', href: '/', isHome: true },
      { label: 'Library', href: '/library' },
      { label: 'Movies', href: '/library?tab=movies' },
      { label: 'Dune' },
    ]);
  });

  it('builds 3-step trails for Title Info and Collection pages without fake tiers', () => {
    expect(
      buildHeaderBreadcrumbs('/movie/603', {
        kind: 'title',
        icon: 'movie',
        title: 'The Matrix',
        backHref: '/discover',
      }),
    ).toEqual([
      { label: 'Home', href: '/', isHome: true },
      { label: 'Discover', href: '/discover' },
      { label: 'The Matrix' },
    ]);

    expect(
      buildHeaderBreadcrumbs('/tv/1396', {
        kind: 'title',
        icon: 'tv',
        title: 'Breaking Bad',
        backHref: '/discover',
      }),
    ).toEqual([
      { label: 'Home', href: '/', isHome: true },
      { label: 'Discover', href: '/discover' },
      { label: 'Breaking Bad' },
    ]);

    expect(
      buildHeaderBreadcrumbs('/collection/10', {
        kind: 'title',
        icon: 'collections_bookmark',
        title: 'Star Wars',
        backHref: '/discover',
      }),
    ).toEqual([
      { label: 'Home', href: '/', isHome: true },
      { label: 'Discover', href: '/discover' },
      { label: 'Star Wars' },
    ]);
  });

  it('builds arr subpage and concise 2-step settings trails', () => {
    expect(
      buildHeaderBreadcrumbs('/arr/wanted', {
        kind: 'title',
        icon: 'playlist_add_check',
        title: 'Wanted',
      }),
    ).toEqual([
      { label: 'Home', href: '/', isHome: true },
      { label: 'Library', href: '/library' },
      { label: 'Wanted' },
    ]);

    const tabs = [
      { id: 'general' as SettingsTabId, label: 'General', icon: 'tune' },
      { id: 'sources' as SettingsTabId, label: 'Sources', icon: 'dns' },
    ];
    expect(
      buildHeaderBreadcrumbs('/settings', {
        kind: 'tabs',
        tabs,
        active: 'sources',
        onSelect: () => {},
      }),
    ).toEqual([{ label: 'Home', href: '/', isHome: true }, { label: 'Settings' }]);
  });

  it('keeps the Settings tablist out of PageHeader so Breadcrumb owns the full header', () => {
    expect(pageHeaderSrc).not.toContain('role="tablist"');
    expect(pageHeaderSrc).not.toContain('settings-tabs-header');

    const html = render(SettingsMobileTabs, {
      props: { active: 'general' },
    }).body;
    expect(html).toContain('role="tablist"');
    expect(html).toContain('id="settings-tab-general"');
    expect(html).toContain('aria-selected="true"');
    expect(settingsTabsBarSrc).toMatch(/\.settings-tab-bar\s*\{[^}]*display:\s*flex;/);
  });

  it('preserves Discover detail breadcrumbs even when pageHeader is temporarily null', () => {
    expect(buildHeaderBreadcrumbs('/movie/603', null)).toEqual([
      { label: 'Home', href: '/', isHome: true },
      { label: 'Discover', href: '/discover' },
      { label: 'Movie Details' },
    ]);
    expect(buildHeaderBreadcrumbs('/tv/1396', null)).toEqual([
      { label: 'Home', href: '/', isHome: true },
      { label: 'Discover', href: '/discover' },
      { label: 'Series Details' },
    ]);
    expect(buildHeaderBreadcrumbs('/collection/10', null)).toEqual([
      { label: 'Home', href: '/', isHome: true },
      { label: 'Discover', href: '/discover' },
      { label: 'Collection' },
    ]);
  });
});
