import { render } from 'svelte/server';
import { createRawSnippet } from 'svelte';
import { describe, expect, it, vi } from 'vitest';

import DashboardStatusStrip from '$lib/components/dashboard/DashboardStatusStrip.svelte';
import ExpandingPanels from '$lib/components/ui/ExpandingPanels.svelte';
import FormErrorSummary from '$lib/components/ui/FormErrorSummary.svelte';
import HoldToConfirmButton from '$lib/components/ui/HoldToConfirmButton.svelte';
import LucianPagination from '$lib/components/ui/LucianPagination.svelte';
import StorageMeter from '$lib/components/ui/StorageMeter.svelte';

import dashboardStripRaw from '$lib/components/dashboard/DashboardStatusStrip.svelte?raw';
import paginationRaw from '$lib/components/ui/LucianPagination.svelte?raw';
import storageMeterRaw from '$lib/components/ui/StorageMeter.svelte?raw';
import holdBtnRaw from '$lib/components/ui/HoldToConfirmButton.svelte?raw';
import formSummaryRaw from '$lib/components/ui/FormErrorSummary.svelte?raw';
import formValidationRaw from '$lib/components/ui/formValidation.ts?raw';
import expandingRaw from '$lib/components/ui/ExpandingPanels.svelte?raw';

describe('Lucian UX/UI 8-element batch', () => {
  it('keeps MIT license comments and zero light-theme / light-dark() rules', () => {
    const entries: Array<[string, string]> = [
      ['#426', dashboardStripRaw],
      ['#449', paginationRaw],
      ['#472', storageMeterRaw],
      ['#003', holdBtnRaw],
      ['#244', formSummaryRaw],
      ['#244', formValidationRaw],
      ['#389', expandingRaw],
    ];
    for (const [id, raw] of entries) {
      expect(raw).toContain(`Lucian UX/UI Prompt ${id}`);
      expect(raw).toContain('MIT License (c) 2026 Seokwoooo');
      expect(raw).not.toContain('light-dark(');
      expect(raw).not.toContain('prefers-color-scheme: light');
      expect(raw).not.toContain('[data-theme="light"]');
    }
  });

  it('#426 DashboardStatusStrip renders Movies/TV fill rates and System Status breakdown', () => {
    const mkInst = (id: string, plugin: string) => ({
      id,
      plugin,
      name: plugin,
      enabled: true,
      settings: {},
      secrets: [],
      created_at: 1,
      updated_at: 1,
    });
    const mkStatus = (instance_id: string, healthy: boolean) => ({
      instance_id,
      plugin: instance_id,
      name: instance_id,
      enabled: true,
      last_check: { healthy, message: healthy ? 'ok' : 'down', latency_ms: 10 },
      checked_at: 1,
    });
    const { body } = render(DashboardStatusStrip, {
      props: {
        account: { email: 'vip@flasharr.local', rank: 'VIP', expiry: '2027-05-01' },
        isAccountVip: true,
        libraryStats: {
          sonarr_connected: true,
          radarr_connected: true,
          series_count: 14,
          movie_count: 86,
          total_episodes: 100,
          episodes_with_files: 90,
          episodes_missing: 10,
          movies_with_files: 80,
          movies_missing: 6,
          series_size_on_disk: 200_000_000_000,
          movies_size_on_disk: 400_000_000_000,
          total_size_on_disk: 600_000_000_000,
        },
        avgCoverage: 92,
        providerSummary: {
          headline: 'vip@flasharr.local',
          subline: 'Fshare VIP direct speed enabled',
          statusTag: 'Fshare VIP',
          tone: 'ready',
        },
        radarrConnected: true,
        sonarrConnected: true,
        doctorReport: {
          overall_status: 'OK',
          checked_at_ms: 1_700_000_000_000,
          summary: { ok: 6, warn: 0, fail: 0 },
          seeding: [],
          checks: [],
          telemetry: [],
        },
        instances: [
          mkInst('fs-1', 'fshare'),
          mkInst('tb-1', 'torbox'),
          mkInst('pr-1', 'prowlarr'),
          mkInst('st-1', 'stremio'),
        ],
        statuses: {
          'fs-1': mkStatus('fs-1', true),
          'tb-1': mkStatus('tb-1', true),
          'pr-1': mkStatus('pr-1', true),
          'st-1': mkStatus('st-1', true),
        },
      },
    });
    expect(body).toContain('u426-cd bento-card');
    expect(body).toContain('u426-col');
    expect(body).toContain('Movies Library');
    expect(body).toContain('93% | 80/86');
    expect(body).toContain('TV Series Library');
    expect(body).toContain('90% | 90 episodes - 14 Series');
    expect(body).toContain('System Status');
    expect(body).toContain('Healthy');
    expect(body).toContain('Fshare');
    expect(body).toContain('Debrid');
    expect(body).toContain('Integrations');
    expect(body).toContain('Stremio');
    expect(body).toContain('1/1 Healthy');
  });

  it('#449 LucianPagination renders fixed 7-slot window, disabled previous on page 1, and aria-current', () => {
    const { body } = render(LucianPagination, {
      props: { currentPage: 1, totalPages: 20, onPage: vi.fn() },
    });
    expect(body).toContain('aria-current="page"');
    expect(body).toContain('Page 1 of 20');
    expect(body).toContain('u449-pill');
    expect(body).toContain('is-dots');
    expect(body).toMatch(/aria-label="Previous page"[^>]*disabled/);
    expect(body).toContain('20');
  });

  it('#472 StorageMeter renders Movies, TV Series, Other, and Free segments with sr-only readouts', () => {
    const gb = 1024 ** 3;
    const { body } = render(StorageMeter, {
      props: {
        title: 'Volume breakdown',
        totalBytes: 1000 * gb,
        usedBytes: 600 * gb,
        availableBytes: 400 * gb,
        moviesBytes: 250 * gb,
        seriesBytes: 200 * gb,
      },
    });
    expect(body).toContain('Volume breakdown');
    expect(body).toContain('Movies');
    expect(body).toContain('TV Series');
    expect(body).toContain('Other');
    expect(body).toContain('Free');
    expect(body).toContain('role="progressbar"');
  });

  it('#003 HoldToConfirmButton renders progress clip fill layer and accessible hold aria-label', () => {
    const { body } = render(HoldToConfirmButton, {
      props: {
        label: 'Hold to cancel & restart',
        onConfirm: vi.fn(),
      },
    });
    expect(body).toContain('u003-btn');
    expect(body).toContain('u003-fill');
    expect(body).toContain('Hold to cancel &amp; restart');
    expect(body).toContain('1.2 seconds');
  });

  it('#003 HoldToConfirmButton supports compact iconOnly mode and loading spinner', () => {
    const idle = render(HoldToConfirmButton, {
      props: {
        label: 'Hold to Cancel',
        ariaLabel: 'Hold to cancel Dune',
        icon: 'cancel',
        iconOnly: true,
        size: 'xs',
        tone: 'warning',
        onConfirm: vi.fn(),
      },
    });
    expect(idle.body).toContain('u003-btn');
    expect(idle.body).toContain('is-icon-only');
    expect(idle.body).toContain('aria-label="Hold to cancel Dune"');
    expect(idle.body).not.toContain('<span>Hold to Cancel</span>');
    expect(idle.body).not.toContain('u003-spin');

    const busy = render(HoldToConfirmButton, {
      props: {
        label: 'Hold to Cancel',
        loadingLabel: 'Cancelling…',
        icon: 'cancel',
        iconOnly: true,
        loading: true,
        onConfirm: vi.fn(),
      },
    });
    expect(busy.body).toContain('is-icon-only');
    expect(busy.body).toContain('aria-label="Cancelling…"');
    expect(busy.body).toContain('aria-busy="true"');
    expect(busy.body).toContain('u003-spin');
  });

  it('#244 FormErrorSummary counts only unfixed items and marks fixed items', () => {
    const { body } = render(FormErrorSummary, {
      props: {
        items: [
          {
            key: 'url',
            fieldId: 'prowlarr-url',
            label: 'Server URL',
            message: 'Enter a valid URL.',
            fixed: false,
          },
          {
            key: 'api_key',
            fieldId: 'prowlarr-key',
            label: 'API Key',
            message: '',
            fixed: true,
          },
        ],
      },
    });
    expect(body.replace(/\s+/g, ' ')).toContain('1 field needs attention');
    expect(body).toContain('href="#prowlarr-url"');
    expect(body).toContain('is-fixed');
  });

  it('#389 ExpandingPanels renders all panels with aria-expanded/aria-controls and zero nested buttons', () => {
    const panelContent = createRawSnippet<[string, boolean]>((getId) => ({
      render: () => `<div class="sample-content">Panel ${getId()}</div>`,
    }));
    const { body } = render(ExpandingPanels, {
      props: {
        ariaLabel: 'Settings sections',
        initialActiveId: 'storage',
        items: [
          { id: 'metadata', title: 'Metadata providers', statusText: '2/2 ready' },
          { id: 'storage', title: 'Mounted storage', statusText: '40% used' },
        ],
        panelContent,
      },
    });
    expect(body).toContain('aria-expanded="true"');
    expect(body).toContain('aria-controls="u389-body-storage"');
    expect(body).toContain('Panel metadata');
    expect(body).toContain('Panel storage');
    expect(body).not.toMatch(/<button[^>]*>(?:(?!<\/button>)[\s\S])*?<button/);
  });
});
