import { render } from 'svelte/server';
import { beforeEach, describe, expect, it, vi } from 'vitest';

import { findInvalidVarHexAlpha, findLightThemeRules } from '$lib/__tests__/cssTokens.test';
import BlocklistRow from '$lib/components/arr/BlocklistRow.svelte';
import CollectionEditor from '$lib/components/arr/CollectionEditor.svelte';
import DelayProfileEditor from '$lib/components/arr/DelayProfileEditor.svelte';
import DiskScannerCard from '$lib/components/arr/DiskScannerCard.svelte';
import HistoryRow from '$lib/components/arr/HistoryRow.svelte';
import OutsideListsPanel from '$lib/components/arr/OutsideListsPanel.svelte';
import ProfileEditor from '$lib/components/arr/ProfileEditor.svelte';
import QueueRow from '$lib/components/arr/QueueRow.svelte';
import RootFolderEditor from '$lib/components/arr/RootFolderEditor.svelte';
import TagEditor from '$lib/components/arr/TagEditor.svelte';
import TaskRow from '$lib/components/arr/TaskRow.svelte';
import TrashGuidesSyncPanel from '$lib/components/arr/TrashGuidesSyncPanel.svelte';
import WantedRow from '$lib/components/arr/WantedRow.svelte';
import AlertChannelsPanel from '$lib/components/settings/AlertChannelsPanel.svelte';
import CalendarFeedCard from '$lib/components/settings/CalendarFeedCard.svelte';
import MediaMetadataCard from '$lib/components/settings/MediaMetadataCard.svelte';
import SecurityAccessCard from '$lib/components/settings/SecurityAccessCard.svelte';
import StremioAddonsSettings from '$lib/components/settings/StremioAddonsSettings.svelte';
import SystemDoctorPanel from '$lib/components/settings/SystemDoctorPanel.svelte';
import AccountsTab from '$lib/components/settings/tabs/AccountsTab.svelte';
import DownloadTab from '$lib/components/settings/tabs/DownloadTab.svelte';
import GeneralTab from '$lib/components/settings/tabs/GeneralTab.svelte';
import LogsTab from '$lib/components/settings/tabs/LogsTab.svelte';
import MigrationTab from '$lib/components/settings/tabs/MigrationTab.svelte';
import SourcesTab from '$lib/components/settings/tabs/SourcesTab.svelte';

import delayProfileRaw from '$lib/components/arr/DelayProfileEditor.svelte?raw';
import outsideListsRaw from '$lib/components/arr/OutsideListsPanel.svelte?raw';
import profileEditorRaw from '$lib/components/arr/ProfileEditor.svelte?raw';
import rootFolderRaw from '$lib/components/arr/RootFolderEditor.svelte?raw';
import trashGuidesRaw from '$lib/components/arr/TrashGuidesSyncPanel.svelte?raw';
import alertChannelsRaw from '$lib/components/settings/AlertChannelsPanel.svelte?raw';
import calendarFeedRaw from '$lib/components/settings/CalendarFeedCard.svelte?raw';
import stremioAddonsRaw from '$lib/components/settings/StremioAddonsSettings.svelte?raw';
import accountsTabRaw from '$lib/components/settings/tabs/AccountsTab.svelte?raw';
import downloadTabRaw from '$lib/components/settings/tabs/DownloadTab.svelte?raw';
import integrationsTabRaw from '$lib/components/settings/tabs/IntegrationsTab.svelte?raw';
import logsTabRaw from '$lib/components/settings/tabs/LogsTab.svelte?raw';
import migrationTabRaw from '$lib/components/settings/tabs/MigrationTab.svelte?raw';
import sourcesTabRaw from '$lib/components/settings/tabs/SourcesTab.svelte?raw';

vi.mock('$lib/api/client', () => ({
  get: vi.fn().mockResolvedValue([]),
  post: vi.fn().mockResolvedValue({}),
  put: vi.fn().mockResolvedValue({}),
  patch: vi.fn().mockResolvedValue({}),
  del: vi.fn().mockResolvedValue({}),
  delWithBody: vi.fn().mockResolvedValue({}),
  api: {
    get: vi.fn().mockResolvedValue([]),
    post: vi.fn().mockResolvedValue({}),
    put: vi.fn().mockResolvedValue({}),
    patch: vi.fn().mockResolvedValue({}),
    del: vi.fn().mockResolvedValue({}),
    delWithBody: vi.fn().mockResolvedValue({}),
  },
}));

describe('Sonarr / Radarr / HolyArrs Tile-Grid + Modal Architecture', () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  describe('Library Ops (/arr/settings) tile grids render concise summary cards without leaking inline form walls', () => {
    it('renders empty and populated Quality Profiles as compact tiles + Add Tile without inline form inputs', () => {
      const emptyRender = render(ProfileEditor, {
        props: {
          profiles: [],
          onSave: vi.fn(),
          onRemove: vi.fn(),
        },
      });
      expect(emptyRender.body).toContain('Add quality profile');
      expect(emptyRender.body).not.toContain('id="profile-name-input"');

      const populatedRender = render(ProfileEditor, {
        props: {
          profiles: [
            {
              id: 1,
              name: '4K Remux HDR',
              items: ['WEB-2160p', 'Bluray-2160p Remux', '__cutoff__:Bluray-2160p Remux'],
            },
          ],
          selectedProfileId: 1,
          onSave: vi.fn(),
          onRemove: vi.fn(),
        },
      });
      expect(populatedRender.body).toContain('4K Remux HDR');
      expect(populatedRender.body).toContain('Add quality profile');
    });

    it('renders TRaSH Sync, Delay Profiles, Root Folders, Disk Scanner, Import Lists, Tags & Collections as summary tiles', () => {
      const trash = render(TrashGuidesSyncPanel, {
        props: {
          profiles: [],
          mediaScope: 'movie',
          selectedProfileId: null,
        },
      });
      expect(trash.body).toContain('TRaSH');
      expect(trash.body).not.toContain('textarea');

      const delay = render(DelayProfileEditor, {
        props: { profiles: [], onSave: vi.fn(), onRemove: vi.fn() },
      });
      expect(delay.body).toContain('Default');
      expect(delay.body).toContain('Add delay profile');

      const roots = render(RootFolderEditor, {
        props: {
          mediaScope: 'movie',
          folders: [],
          diskSpace: [],
          onAdd: vi.fn(),
          onRemove: vi.fn(),
        },
      });
      expect(roots.body).toContain('Add root folder');
      expect(roots.body).not.toContain('id="new-root-folder-input"');

      const scanner = render(DiskScannerCard, {
        props: { mediaScope: 'movie', folders: [] },
      });
      expect(scanner.body).toContain('media naming');
      expect(scanner.body).not.toContain('id="disk-scan-path"');

      const lists = render(OutsideListsPanel, {
        props: {
          mediaScope: 'movie',
          profiles: [],
          rootFolders: [],
        },
      });
      expect(lists.body).toContain('Add import list');

      const tagsEmpty = render(TagEditor, {
        props: { tags: [], onSave: vi.fn(), onRemove: vi.fn() },
      });
      expect(tagsEmpty.body).toContain('Add Tags');

      const tagsPopulated = render(TagEditor, {
        props: {
          tags: [{ id: 1, label: 'viet-vip' }],
          onSave: vi.fn(),
          onRemove: vi.fn(),
        },
      });
      expect(tagsPopulated.body).toContain('Manage Tags');
      expect(tagsPopulated.body).toContain('viet-vip');

      const cols = render(CollectionEditor, {
        props: { collections: [], onSave: vi.fn() },
      });
      expect(cols.body).toContain('Collections');
    });
  });

  describe('App Settings (/settings) tabs render Functional Clusters + Status Tiles with closed Modal editors', () => {
    it('renders GeneralTab, SystemDoctorPanel, MediaMetadataCard, and SecurityAccessCard as compact tiles', () => {
      const doctor = render(SystemDoctorPanel);
      expect(doctor.body).toContain('doctor-panel');

      const mockMetadataProviders = [
        {
          provider: 'tmdb',
          configured: true,
          source: 'database',
          maskedKey: '••••abcd',
          reachable: true,
          message: 'Healthy',
        },
        {
          provider: 'tvdb',
          configured: false,
          source: 'none',
          maskedKey: '',
          reachable: null,
          message: '',
        },
      ];

      const metadata = render(MediaMetadataCard, {
        props: {
          metadataProviders: mockMetadataProviders,
        },
      });
      expect(metadata.body).toContain('TMDB');
      expect(metadata.body).toContain('TheTVDB');
      expect(metadata.body).not.toContain('type="password"');

      const security = render(SecurityAccessCard, {
        props: {
          initialAuthConfig: {
            auth_mode: 'builtin',
            proxy_user_header: 'Remote-User',
            trusted_proxies: [],
            trusted_proxy_enabled: false,
            local_auth_enabled: true,
            api_key_auth_enabled: true,
            authenticated_via_proxy: false,
          },
          initialApiKeySet: true,
        },
      });
      expect(security.body).toContain('API key');
      expect(security.body).not.toContain('type="password"');

      const general = render(GeneralTab, {
        props: {
          metadataProviders: mockMetadataProviders,
          storageStatus: {
            path: '/media',
            mounted: true,
            read_only: false,
            total_bytes: 1_000_000_000_000,
            available_bytes: 600_000_000_000,
            used_bytes: 400_000_000_000,
            used_percent: 40,
            message: 'Mounted',
          },
          systemHealth: null,
          initialAuthConfig: null,
          initialApiKeySet: true,
          onRefresh: vi.fn(),
        },
      });
      expect(general.body).toContain('TMDB');
    });

    it('renders AccountsTab, DownloadTab, SourcesTab, StremioAddonsSettings, AlertChannelsPanel, CalendarFeedCard, and LogsTab without inline form sprawl', () => {
      const accounts = render(AccountsTab, {
        props: {
          torboxConfig: {
            enabled: false,
            base_url: 'https://api.torbox.app',
            api_key: '',
            cache_timeout_secs: 300,
            show_cached_as_source: true,
          },
          torboxAccountProfile: null,
          onReload: vi.fn().mockResolvedValue(undefined),
        },
      });
      expect(accounts.body).toContain('Add account');

      const download = render(DownloadTab, {
        props: {
          initialDirectory: '/downloads',
          initialConcurrency: 3,
          initialSegments: 4,
          initialReassign: 512,
          initialAutoSpeedUp: true,
        },
      });
      expect(download.body).toContain('HTTP');
      expect(download.body).toContain('BitTorrent');
      expect(download.body).not.toContain('type="number"');

      const sources = render(SourcesTab, {
        props: {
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
          folderImportedSourceCountValue: 6178,
          savedFolderSourceUrl: '',
        },
      });
      for (const title of [
        'Prowlarr',
        'Fshare',
        'Stremio',
        'Web Stream Sources',
        'Nuvio',
        'YouTube',
      ]) {
        expect(sources.body).toContain(title);
      }
      expect(sources.body).toContain('6,178');
      expect(sources.body).not.toContain('id="prowlarr-key"');
      expect(sources.body).not.toContain('id="fshare-single-url"');

      const stremio = render(StremioAddonsSettings);
      expect(stremio.body).toContain('Add Stremio addon');
      expect(stremio.body).not.toContain('id="stremio-install-url"');

      const alerts = render(AlertChannelsPanel, {
        props: {
          plugins: [],
          instances: [],
          statuses: {},
          onOpenAdd: vi.fn(),
          onOpenEdit: vi.fn(),
          onToggleEnabled: vi.fn(),
          onRequestDelete: vi.fn(),
        },
      });
      expect(alerts.body).toContain('Outbound push notifications');
      expect(alerts.body).toContain('Add notification');

      const calendar = render(CalendarFeedCard);
      expect(calendar.body).toContain('Calendar iCal feed (.ics)');
      expect(calendar.body).toContain('Copy .ics Link');
      expect(calendar.body).toContain('Feed Details');

      const logs = render(LogsTab, {
        props: { logs: [], activities: [], activeCategory: 'services' },
      });
      expect(logs.body).toContain('Server logs');
    });

    it('renders populated Library Ops operational table rows without raw radarr/sonarr wire tokens', () => {
      const wanted = render(WantedRow, {
        props: {
          row: {
            kind: 'single',
            rowKey: 'radarr:1',
            item: {
              rowKey: 'radarr:1',
              id: 1,
              library: 'radarr',
              mediaKind: 'movie',
              rawTitle: 'Dune: Part Two',
              displayTitle: 'Dune: Part Two',
              episodeCode: null,
              episodeTitle: null,
              season: null,
              episode: null,
              year: 2024,
              monitored: true,
              hasFile: false,
              tmdbId: 693134,
              tvdbId: null,
              seriesLibraryId: null,
              posterUrl: null,
              monogram: 'DP',
              qualityProfile: 'Vietnamese VIP Preferred',
              inFlightState: null,
              detailHref: '/movie/693134',
            },
          },
          onSearchItem: vi.fn(),
          onSearchSeriesGroup: vi.fn(),
          onInspect: vi.fn(),
        },
      });
      expect(wanted.body).toContain('Dune: Part Two');
      expect(wanted.body).toContain('Movie');
      expect(wanted.body).not.toContain('>radarr<');

      const queue = render(QueueRow, {
        props: {
          item: {
            id: 10,
            library: 'radarr',
            title: 'Dune.Part.Two.2024.2160p.WEB-DL.DV.Atmos.HEVC.VietDub.mkv',
            status: 'held',
            progress: 0,
            size: 15_000_000_000,
            size_left: 15_000_000_000,
            eta: 0,
          },
          onGrab: vi.fn(),
          onRemove: vi.fn(),
          onInspect: vi.fn(),
          onRequestRemove: vi.fn(),
        },
      });
      expect(queue.body).toContain('Delay Hold');
      expect(queue.body).toContain('Grab Now');
      expect(queue.body).toContain('VietDub');
      expect(queue.body).not.toContain('>radarr<');

      const history = render(HistoryRow, {
        props: {
          item: {
            id: 4,
            library: 'sonarr',
            title: 'Severance.S01E03.2160p.WEB-DL.DV.Atmos.HEVC.mkv',
            event_type: 'download_folder_imported',
            quality: 'WEB-DL-2160p',
            downloaded: '/media/tv/Severance/S01E03.mkv',
            failed: false,
          },
          onMarkFailed: vi.fn(),
          onInspect: vi.fn(),
        },
      });
      expect(history.body).toContain('Imported to Library');
      expect(history.body).toContain('TV Series');
      expect(history.body).not.toContain('download_folder_imported');
      expect(history.body).not.toContain('>sonarr<');

      const blocklist = render(BlocklistRow, {
        props: {
          item: {
            id: 7,
            library: 'radarr',
            title: 'Dune.Part.Two.2024.HDCAM.XVID-BAD.avi',
            quality: 'CAM',
          },
          checked: true,
          onToggleSelect: vi.fn(),
          onRemove: vi.fn(),
          onInspect: vi.fn(),
        },
      });
      expect(blocklist.body).toContain('Unblock');
      expect(blocklist.body).toContain('Movie');
      expect(blocklist.body).not.toContain('>radarr<');

      const task = render(TaskRow, {
        props: {
          job: {
            displayKey: 'library_rescan',
            wireName: 'RefreshMonitoredDownloads',
            title: 'Library Disk Rescan',
            scope: 'Root Folders + MediaProbe',
            summary: 'Scans root folders for new files.',
            interval: '6h',
            lastExecution: 1_730_000_000_000,
            nextExecution: 1_730_021_600_000,
          },
          onRun: vi.fn(),
          onInspect: vi.fn(),
        },
      });
      expect(task.body).toContain('Library Disk Rescan');
      expect(task.body).toContain('Every 6h');
      expect(task.body).toContain('Run Now');
    });

    it('keeps MigrationTab free of nested role="tablist" (no tabs-inside-tabs on /settings)', () => {
      const migration = render(MigrationTab);
      expect(migration.body).not.toContain('role="tablist"');
    });

    it('enforces Cyber-Dark Elite CSS token hygiene and zero-polling across refactored settings and arr surfaces', () => {
      for (const raw of [
        profileEditorRaw,
        trashGuidesRaw,
        delayProfileRaw,
        rootFolderRaw,
        outsideListsRaw,
        accountsTabRaw,
        downloadTabRaw,
        sourcesTabRaw,
        stremioAddonsRaw,
        alertChannelsRaw,
        calendarFeedRaw,
        integrationsTabRaw,
        logsTabRaw,
        migrationTabRaw,
      ]) {
        expect(findInvalidVarHexAlpha(raw)).toEqual([]);
        expect(findLightThemeRules(raw)).toEqual([]);
        expect(raw).not.toContain('setInterval(');
      }
    });
  });
});
