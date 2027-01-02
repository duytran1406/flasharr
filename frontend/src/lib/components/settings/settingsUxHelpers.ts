import type { DoctorStatusDto } from '$lib/api/generated/DoctorStatusDto';
import type { SettingsTabId } from './settingsTabs';

export interface DoctorQuickAction {
  label: string;
  href: '/settings' | '/settings?tab=accounts' | '/arr/settings';
  tab?: SettingsTabId;
  icon: string;
}

export interface DoctorCheckInsight {
  whatChecked: string;
  whyItMatters: string;
  action?: DoctorQuickAction;
}

export function doctorStatusLabel(status: DoctorStatusDto): string {
  if (status === 'FAIL') return 'Action Needed';
  if (status === 'WARN') return 'Advisory';
  return 'Healthy';
}

export function doctorImpactForCheck(checkId: string, status: DoctorStatusDto): DoctorCheckInsight {
  switch (checkId) {
    case 'sqlite-wal-fs':
      return {
        whatChecked: 'AppData database mount filesystem (local disk vs NFS/SMB network share)',
        whyItMatters:
          status === 'OK'
            ? 'Local POSIX storage keeps SQLite write-ahead locks fast and corruption-free.'
            : 'Running SQLite on NFS or SMB network mounts risks broken locks and database corruption during library scans.',
      };
    case 'hardlink-topology':
      return {
        whatChecked: 'Mount topology across download staging and movie/TV library folders',
        whyItMatters:
          status === 'OK'
            ? 'Downloads and library roots share a mount. This topology check does not confirm that the filesystem or permissions allow hardlinks.'
            : 'Hardlinks require a shared mount. If Flasharr copies instead, the two files can use 2× disk space while seeding.',
        action:
          status === 'OK'
            ? undefined
            : {
                label: 'Open Download Config',
                href: '/settings',
                tab: 'download',
                icon: 'folder_open',
              },
      };
    case 'root-downloads':
      return {
        whatChecked: 'Download staging folder write permissions and free disk headroom',
        whyItMatters:
          status === 'OK'
            ? 'Active HTTP segments and BitTorrent payloads can write at full disk throughput.'
            : 'Missing write permissions or low free space (< 10 GiB) will stall or fail incoming downloads.',
        action:
          status === 'OK'
            ? undefined
            : {
                label: 'Open Download Config',
                href: '/settings',
                tab: 'download',
                icon: 'download',
              },
      };
    case 'root-movies':
    case 'root-series':
      return {
        whatChecked: 'Media library root folder existence, write access, and capacity headroom',
        whyItMatters:
          status === 'OK'
            ? 'Finished movies and episodes can be placed directly into your media server folders.'
            : 'Unwritable or unconfigured library folders block automatic post-download import into Jellyfin, Emby, or Plex.',
        action:
          status === 'OK'
            ? undefined
            : {
                label: 'Open Library Folders',
                href: '/arr/settings',
                icon: 'tune',
              },
      };
    case 'bt-staging-hygiene':
      return {
        whatChecked: 'BitTorrent post-import seeding goals and temporary staging folder cleanup',
        whyItMatters:
          status === 'OK'
            ? 'Torrents meet tracker seeding rules automatically without accumulating leftover staging copies.'
            : 'Without automatic post-seed staging cleanup, completed torrent folders stay in /downloads indefinitely.',
        action:
          status === 'OK'
            ? undefined
            : {
                label: 'Open Seeding Rules',
                href: '/settings',
                tab: 'download',
                icon: 'hub',
              },
      };
    case 'providers-metadata':
      return {
        whatChecked: 'TMDB and TheTVDB metadata provider credentials',
        whyItMatters:
          status === 'OK'
            ? 'Discover posters, trailers, franchise collections, and TV episode numbering resolve cleanly.'
            : 'Without TMDB/TheTVDB keys, Discover shelves, trailers, and automatic library matching cannot resolve titles.',
      };
    case 'providers-acquisition':
      return {
        whatChecked: 'Configured VIP/Debrid accounts, catalogs, and torrent search indexers',
        whyItMatters:
          status === 'OK'
            ? 'Smart Search and automatic grabs can query high-speed VIP/Debrid and torrent sources.'
            : 'Adding Fshare VIP, TorBox debrid, or built-in trackers unlocks full automated release discovery.',
        action:
          status === 'OK'
            ? undefined
            : {
                label: 'Open Accounts',
                href: '/settings?tab=accounts',
                tab: 'general',
                icon: 'key',
              },
      };
    case 'providers-dubbing':
      return {
        whatChecked: 'Dubarr V2 API key configuration and live service reachability',
        whyItMatters:
          status === 'OK'
            ? 'Vietnamese dubbing jobs can reach Dubarr V2 through the server-side proxy.'
            : 'Missing credentials or an unreachable Dubarr V2 endpoint blocks Vietnamese dubbing workflows.',
        action:
          status === 'OK'
            ? undefined
            : {
                label: 'Open Integrations',
                href: '/settings',
                tab: 'integrations',
                icon: 'hub',
              },
      };
    case 'providers-health':
      return {
        whatChecked: 'Live health checks across enabled accounts, indexers, and integrations',
        whyItMatters:
          status === 'OK'
            ? 'Every enabled account, indexer, and integration responded healthy on its last check.'
            : 'Degraded integrations may be skipped during searches or miss library refresh notifications until fixed.',
        action:
          status === 'OK'
            ? undefined
            : {
                label: 'Inspect Integrations',
                href: '/settings',
                tab: 'integrations',
                icon: 'hub',
              },
      };
    default:
      return {
        whatChecked: 'Host runtime and integration preflight probe',
        whyItMatters:
          status === 'OK'
            ? 'Verified healthy against Flasharr production preflight thresholds.'
            : 'Review the details and recommended fix below to restore optimal operation.',
      };
  }
}

export const ALERT_PLUGIN_SLUGS = ['discord', 'telegram', 'ntfy', 'webhook'] as const;
export type AlertPluginSlug = (typeof ALERT_PLUGIN_SLUGS)[number];

export function isAlertPlugin(slug: string): slug is AlertPluginSlug {
  return (ALERT_PLUGIN_SLUGS as readonly string[]).includes(slug);
}

export interface AlertTriggerSpec {
  key: 'on_grab' | 'on_import' | 'on_upgrade' | 'on_failure' | 'on_provider_degraded';
  shortLabel: string;
  label: string;
  description: string;
  defaultEnabled: boolean;
}

export const ALERT_TRIGGER_SPECS: readonly AlertTriggerSpec[] = [
  {
    key: 'on_grab',
    shortLabel: 'On Grab',
    label: 'Notify on Grab',
    description: 'When a release is selected and starts downloading.',
    defaultEnabled: false,
  },
  {
    key: 'on_import',
    shortLabel: 'On Import',
    label: 'Notify on Import',
    description: 'When a movie or TV episode finishes importing into your library.',
    defaultEnabled: true,
  },
  {
    key: 'on_upgrade',
    shortLabel: 'On Upgrade',
    label: 'Notify on Quality Upgrade',
    description: 'When a higher-scored release upgrades an existing library file.',
    defaultEnabled: true,
  },
  {
    key: 'on_failure',
    shortLabel: 'On Failure',
    label: 'Notify on Failure',
    description: 'When a download fails across all fallback tiers.',
    defaultEnabled: true,
  },
  {
    key: 'on_provider_degraded',
    shortLabel: 'Provider Degraded',
    label: 'Notify on Provider Degraded',
    description: 'When an enabled account, indexer, or integration fails health checks.',
    defaultEnabled: true,
  },
];

export function isTriggerFieldName(name: string): boolean {
  return ALERT_TRIGGER_SPECS.some((spec) => spec.key === name);
}

export function extractAlertTriggers(
  settings: Record<string, unknown> | null | undefined,
): AlertTriggerSpec[] {
  const map = settings ?? {};
  return ALERT_TRIGGER_SPECS.filter((spec) => {
    const raw = map[spec.key];
    if (typeof raw === 'boolean') return raw;
    return spec.defaultEnabled;
  });
}

export interface SeedingPreset {
  id: 'stop_on_import' | 'community_1x' | 'private_safe';
  label: string;
  badge: string;
  ratio: number;
  timeMinutes: number;
  cleanup: boolean;
  summary: string;
}

export const SEEDING_PRESETS: readonly SeedingPreset[] = [
  {
    id: 'stop_on_import',
    label: 'Stop on Import',
    badge: '0.0×',
    ratio: 0,
    timeMinutes: 0,
    cleanup: true,
    summary: 'Public trackers only — stops seeding right after library import and cleans staging.',
  },
  {
    id: 'community_1x',
    label: 'Community 1.0×',
    badge: '1.0×',
    ratio: 1.0,
    timeMinutes: 0,
    cleanup: true,
    summary: 'Fair 1:1 share — seeds until upload equals file size, then cleans staging.',
  },
  {
    id: 'private_safe',
    label: 'Private Tracker Safe',
    badge: '1.5× / 48h',
    ratio: 1.5,
    timeMinutes: 2880,
    cleanup: true,
    summary: 'Prevents Hit-and-Run warnings on private Torznab trackers (1.5× or 48 hours).',
  },
];

export function matchingSeedingPresetId(
  ratio: number,
  timeMinutes: number,
  cleanup: boolean,
): SeedingPreset['id'] | null {
  const numRatio = Number(ratio);
  const numTime = Number(timeMinutes);
  const found = SEEDING_PRESETS.find(
    (preset) =>
      Math.abs(preset.ratio - numRatio) < 0.001 &&
      preset.timeMinutes === numTime &&
      preset.cleanup === cleanup,
  );
  return found?.id ?? null;
}

export function formatSeedDuration(minutes: number): string {
  const clean = Math.max(0, Math.floor(Number(minutes) || 0));
  if (clean === 0) return 'No time cap — seeds until target ratio is met';
  if (clean < 60) return `${clean} min max`;
  const hours = Math.floor(clean / 60);
  const remMins = clean % 60;
  if (hours >= 24 && remMins === 0 && hours % 24 === 0) {
    const days = hours / 24;
    return `${hours} hours (${days} ${days === 1 ? 'day' : 'days'}) max`;
  }
  if (remMins === 0) {
    return `${hours} ${hours === 1 ? 'hour' : 'hours'} max`;
  }
  return `${hours}h ${remMins}m max`;
}
