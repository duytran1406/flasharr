import { render } from 'svelte/server';
import { describe, expect, it } from 'vitest';

import SettingsMobileTabs from '$lib/components/settings/SettingsMobileTabs.svelte';
import settingsTabsRaw from '$lib/components/settings/SettingsMobileTabs.svelte?raw';
import GeneralTab from '$lib/components/settings/tabs/GeneralTab.svelte';
import SourcesTab from '$lib/components/settings/tabs/SourcesTab.svelte';
import sourcesTabRaw from '$lib/components/settings/tabs/SourcesTab.svelte?raw';
import DownloadTab from '$lib/components/settings/tabs/DownloadTab.svelte';
import IntegrationsTab from '$lib/components/settings/tabs/IntegrationsTab.svelte';
import {
  filterSettingsSearch,
  splitHighlightSegments,
} from '$lib/components/settings/settingsSearchIndex';

describe('Settings quick-navigate search & Lucian #027 / #389 tabs', () => {
  it('filters settings targets accurately across tabs and #389 general panels', () => {
    const dubarrHits = filterSettingsSearch('dubarr');
    expect(dubarrHits[0]?.tab).toBe('integrations');
    expect(dubarrHits[0]?.anchorId).toBe('dubbing-settings-heading');
    expect(dubarrHits[0]?.panelId).toBe('dubbing');

    expect(filterSettingsSearch('doctor')[0]?.panelId).toBe('system');
    expect(filterSettingsSearch('storage')[0]?.panelId).toBe('storage');
    expect(filterSettingsSearch('tmdb')[0]?.panelId).toBe('storage');
    expect(filterSettingsSearch('password')[0]?.panelId).toBe('accounts');
    expect(filterSettingsSearch('api key')[0]?.panelId).toBe('accounts');
    expect(filterSettingsSearch('wizard')[0]?.panelId).toBe('library');
    expect(filterSettingsSearch('profile')[0]?.panelId).toBe('library');

    const fshareHits = filterSettingsSearch('fshare');
    expect(fshareHits.some((h) => h.tab === 'general' && h.panelId === 'accounts')).toBe(true);
    expect(fshareHits.some((h) => h.tab === 'sources')).toBe(true);

    const stremioHits = filterSettingsSearch('stremio');
    expect(stremioHits[0]?.tab).toBe('sources');
    expect(stremioHits[0]?.anchorId).toBe('stremio-addons-title');
    expect(stremioHits[0]?.panelId).toBe('stremio');
    expect(filterSettingsSearch('prowlarr')[0]?.panelId).toBe('prowlarr');
    expect(filterSettingsSearch('fshare').find((h) => h.tab === 'sources')?.panelId).toBe('fshare');
  });

  it('splits highlight segments case-insensitively while preserving original casing', () => {
    const segments = splitHighlightSegments('Dubarr V2 · Vietnamese Dubbing', 'dubarr');
    expect(segments).toEqual([
      { text: 'Dubarr', match: true },
      { text: ' V2 · Vietnamese Dubbing', match: false },
    ]);
  });

  it('renders Lucian #027 expanding search inside full-width Settings tablist', () => {
    expect(settingsTabsRaw).toContain('Lucian UX/UI Prompt #027');
    expect(settingsTabsRaw).toContain('MIT License (c) 2026 Seokwoooo');
    expect(settingsTabsRaw).not.toContain('light-dark(');
    expect(settingsTabsRaw).not.toContain('prefers-color-scheme: light');

    const { body } = render(SettingsMobileTabs, {
      props: { active: 'general' },
    });
    expect(body).toContain('role="tablist"');
    expect(body).toContain('role="combobox"');
    expect(body).toContain('role="listbox"');
    expect(body).toContain('General');
    expect(body).not.toContain('id="settings-tab-accounts"');
    expect(body).toContain('Download Config');
    expect(body).toContain('Integrations');
    expect(body).toContain('Sources');
    expect(body).toContain('Logs');
  });

  it('renders GeneralTab as 4 cohesive #389 expanding management panels without bottom extras sprawl', () => {
    const { body } = render(GeneralTab, {
      props: {
        metadataProviders: [],
        storageStatus: null,
        systemHealth: { status: 'ok', version: '3.0.0' },
      },
    });
    expect(body).toContain('u389');
    expect(body).toContain('u389-ic');
    expect(body).toContain('System &amp; Health');
    expect(body).toContain('Storage &amp; Media');
    expect(body).toContain('Accounts');
    expect(body).toContain('Add account');
    expect(body).toContain('Library &amp; Automation');
    expect(body).toContain('Change password');
    expect(body).toContain('inline-password-drawer');
    expect(body).not.toContain('general-extras');
  });

  const sourceProps = {
    integrationStatusValue: {
      sonarr: null,
      radarr: null,
      prowlarr: {
        enabled: false,
        configured: false,
        reachable: null,
        message: '',
        checked_at: null,
      },
      loading: false,
      error: null,
    },
    folderImportedSourceCountValue: 0,
    savedFolderSourceUrl: '',
  };

  it('renders six sibling source panels in order with compact rails and default Stremio', () => {
    const { body } = render(SourcesTab, { props: sourceProps });
    const ids = ['prowlarr', 'fshare', 'stremio', 'web-stream', 'nuvio', 'youtube'];
    expect(
      [...body.matchAll(/aria-controls="u389-body-([^"]+)"/g)].map((match) => match[1]),
    ).toEqual(ids);
    for (const title of [
      'Prowlarr',
      'Fshare',
      'Stremio',
      'Web Stream Sources',
      'Nuvio',
      'YouTube',
    ]) {
      expect(body).toContain(`>${title}</span>`);
    }
    expect(body).toContain('--u389-collapsed-w: 58px');
    expect(body).not.toContain('wide-collapsed');
    expect(sourcesTabRaw).toContain('container-type: inline-size');
    expect(sourcesTabRaw).toContain('@container (max-width: 1040px)');
    expect(body).toContain('aria-expanded="true" aria-controls="u389-body-stremio"');
    expect(body.match(/ inert[ >]/g)).toHaveLength(5);
    for (const accent of ['#f97316', '#ef5350', '#9966CC', '#22d3ee', '#34d399', '#fb7185'])
      expect(body).toContain(accent);
  });

  it('isolates source controls and suppresses duplicate embedded headings', () => {
    const { body } = render(SourcesTab, { props: sourceProps });
    const content = (id: string) => body.split(`id="u389-body-${id}"`)[1].split('</section>')[0];
    expect(content('stremio')).not.toContain('source-web-stream-title');
    expect(content('stremio')).not.toContain('API keys are write-only');
    expect(content('web-stream')).toContain('authorized public JSON');
    expect(content('web-stream')).not.toContain('trusted plugin manifests');
    expect(content('nuvio')).toContain('manifests and scripts you trust');
    expect(content('nuvio')).not.toContain('official YouTube Data API');
    expect(content('youtube')).toContain('official YouTube Data API');
    expect(body).not.toMatch(/<h[23][^>]*>(Web stream sources|Nuvio plugins|YouTube)<\/h[23]>/);
  });

  it('maps each new settings search result to its independent panel and anchor', () => {
    for (const [query, id] of [
      ['web stream', 'web-stream'],
      ['nuvio', 'nuvio'],
      ['youtube', 'youtube'],
    ]) {
      const hit = filterSettingsSearch(query).find((item) => item.id === `sources-${id}`);
      expect(hit).toMatchObject({ tab: 'sources', panelId: id, anchorId: `source-${id}-title` });
      const { body } = render(SourcesTab, { props: { ...sourceProps, requestedPanelId: id } });
      expect(body).toContain(`aria-expanded="true" aria-controls="u389-body-${id}"`);
      expect(body).toContain(`id="source-${id}-title"`);
    }
  });

  it('renders DownloadTab with Lucian #228 spotlight deck and IntegrationsTab with #389 panels', () => {
    const dl = render(DownloadTab, {
      props: {
        initialDirectory: '/downloads',
        initialConcurrency: 3,
        initialSegments: 4,
        initialReassign: 512,
        initialAutoSpeedUp: false,
      },
    });
    expect(dl.body).toContain('u228');
    expect(dl.body).toContain('HTTP &amp; VIP Segmented Engine');
    expect(dl.body).not.toContain('type="number"');

    const integ = render(IntegrationsTab, {
      props: {
        apiKeySet: true,
      },
    });
    expect(integ.body).toContain('u389');
    expect(integ.body).toContain('u389-ic');
    expect(integ.body).toContain('Dubarr V2 · Dubbing');
    expect(integ.body).toContain('Media Servers &amp; Arr');
    expect(integ.body).toContain('Alerts &amp; Calendar');
    expect(integ.body).toContain('Subtitles · Bazarr-lite');
  });
});
