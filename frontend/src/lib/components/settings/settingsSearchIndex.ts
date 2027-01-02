import type { SettingsTabId } from './settingsTabs';

export type SettingsSearchViewId = SettingsTabId | 'migration';

export interface SettingsSearchTarget {
  id: string;
  title: string;
  description: string;
  tab: SettingsSearchViewId;
  tabLabel: string;
  anchorId?: string;
  panelId?: string;
  keywords: readonly string[];
  accent: string;
}

export interface HighlightSegment {
  text: string;
  match: boolean;
}

export const DEFAULT_RECENT_QUERIES: readonly string[] = ['Fshare', 'Dubarr', 'Storage', 'Stremio'];

export const SETTINGS_SEARCH_INDEX: readonly SettingsSearchTarget[] = [
  {
    id: 'general-metadata',
    title: 'Metadata providers (TMDB & TheTVDB)',
    description: 'API keys for posters, ratings, trailers, and TV episode numbering',
    tab: 'general',
    tabLabel: 'General',
    anchorId: 'general-metadata',
    panelId: 'storage',
    keywords: ['tmdb', 'tvdb', 'metadata', 'poster', 'key', 'general'],
    accent: 'linear-gradient(140deg, var(--cui-gold), var(--cui-warning))',
  },
  {
    id: 'general-storage',
    title: 'Mounted storage & disk usage',
    description: 'Total volume capacity and Movies/TV footprint across library roots',
    tab: 'general',
    tabLabel: 'General',
    anchorId: 'general-storage',
    panelId: 'storage',
    keywords: ['storage', 'disk', 'space', 'volume', 'mount', 'zfs', 'general'],
    accent: 'linear-gradient(140deg, var(--cui-primary), var(--cui-info))',
  },
  {
    id: 'general-admin',
    title: 'Administrator account & password',
    description: 'Active admin identity and password rotation',
    tab: 'general',
    tabLabel: 'General',
    anchorId: 'general-admin',
    panelId: 'accounts',
    keywords: ['admin', 'password', 'user', 'identity', 'login', 'general'],
    accent: 'linear-gradient(140deg, var(--cui-secondary), var(--cui-success))',
  },
  {
    id: 'general-runtime',
    title: 'Flasharr service & live socket',
    description: 'Server health status, version info, and /api/ws connection',
    tab: 'general',
    tabLabel: 'General',
    anchorId: 'general-runtime',
    panelId: 'system',
    keywords: ['service', 'health', 'version', 'websocket', 'ws', 'runtime'],
    accent: 'linear-gradient(140deg, var(--cui-info), var(--cui-primary))',
  },
  {
    id: 'system-doctor',
    title: 'System Doctor',
    description: 'Automated diagnostics across storage, database, and providers',
    tab: 'general',
    tabLabel: 'General',
    anchorId: 'system-doctor-heading',
    panelId: 'system',
    keywords: ['doctor', 'diagnostics', 'health', 'check', 'general'],
    accent: 'linear-gradient(140deg, var(--cui-success), var(--cui-primary))',
  },
  {
    id: 'runtime-onboarding',
    title: 'Setup wizard & onboarding',
    description: 'Re-run guided onboarding or jump to Arr migration',
    tab: 'general',
    tabLabel: 'General',
    anchorId: 'onboarding-heading',
    panelId: 'library',
    keywords: ['setup', 'wizard', 'onboarding', 'sync', 'migrate'],
    accent: 'linear-gradient(140deg, var(--cui-primary), var(--cui-accent))',
  },
  {
    id: 'security-auth-sso',
    title: 'Authentication & trusted proxy SSO',
    description: 'Built-in login, proxy header auth, and trusted subnets',
    tab: 'general',
    tabLabel: 'General',
    anchorId: 'general-auth-sso',
    panelId: 'accounts',
    keywords: ['auth', 'sso', 'proxy', 'security', 'login', 'trusted'],
    accent: 'linear-gradient(140deg, var(--cui-accent), var(--cui-primary))',
  },
  {
    id: 'security-api-key',
    title: 'Admin header API key',
    description: 'Rotate or inspect the Flasharr X-Api-Key secret',
    tab: 'general',
    tabLabel: 'General',
    anchorId: 'general-api-key-title',
    panelId: 'accounts',
    keywords: ['api', 'key', 'token', 'secret', 'security', 'rotate', 'mcp'],
    accent: 'linear-gradient(140deg, var(--cui-warning), var(--cui-danger))',
  },
  {
    id: 'library-rules-bridge',
    title: 'Media profiles, lists & notifications',
    description: 'Jump to embedded Library Ops rules and quality profiles',
    tab: 'general',
    tabLabel: 'General',
    anchorId: 'general-library-bridge',
    panelId: 'library',
    keywords: ['profile', 'quality', 'list', 'library', 'rules', 'bridge'],
    accent: 'linear-gradient(140deg, var(--cui-info), var(--cui-accent))',
  },
  {
    id: 'accounts-providers',
    title: 'Fshare & TorBox accounts',
    description: 'Manage VIP sessions, TorBox debrid keys, and test connections',
    tab: 'general',
    tabLabel: 'General',
    anchorId: 'accounts-providers-section',
    panelId: 'accounts',
    keywords: ['fshare', 'torbox', 'vip', 'account', 'login', 'debrid', 'key'],
    accent: 'linear-gradient(140deg, var(--cui-danger), var(--cui-warning))',
  },
  {
    id: 'accounts-bridges',
    title: 'Other debrid & stream bridges',
    description: 'Real-Debrid, AllDebrid, and Premiumize via Stremio addons',
    tab: 'general',
    tabLabel: 'General',
    anchorId: 'accounts-bridges-title',
    panelId: 'accounts',
    keywords: ['debrid', 'real-debrid', 'alldebrid', 'premiumize', 'bridge'],
    accent: 'linear-gradient(140deg, var(--cui-success), var(--cui-secondary))',
  },
  {
    id: 'download-http-engine',
    title: 'HTTP download engine',
    description: 'Download directory, concurrency, segments per file, and auto speed-up',
    tab: 'download',
    tabLabel: 'Download Config',
    anchorId: 'download-engine-title',
    keywords: ['download', 'http', 'concurrency', 'segments', 'speed', 'directory', 'path'],
    accent: 'linear-gradient(140deg, var(--cui-primary), var(--cui-secondary))',
  },
  {
    id: 'download-bt-engine',
    title: 'BitTorrent & seeding engine',
    description: 'Built-in torrent client limits, ports, and seeding rules',
    tab: 'download',
    tabLabel: 'Download Config',
    anchorId: 'torrent-engine-title',
    keywords: ['torrent', 'bittorrent', 'seeding', 'ratio', 'port', 'dht', 'bt'],
    accent: 'linear-gradient(140deg, var(--cui-gold), var(--cui-primary))',
  },
  {
    id: 'integrations-dubarr',
    title: 'Dubarr V2 · Vietnamese Dubbing',
    description: 'Dubarr endpoint, API key, voice language, and budget limits',
    tab: 'integrations',
    tabLabel: 'Integrations',
    anchorId: 'dubbing-settings-heading',
    panelId: 'dubbing',
    keywords: [
      'dubarr',
      'dubbing',
      'vietnamese',
      'vietdub',
      'vibi',
      'elevenlabs',
      'minimax',
      'voice',
    ],
    accent: 'linear-gradient(140deg, var(--cui-accent), var(--cui-secondary))',
  },
  {
    id: 'integrations-alerts',
    title: 'Outbound push notifications',
    description: 'Discord, Telegram, webhook, and push alert channels',
    tab: 'integrations',
    tabLabel: 'Integrations',
    anchorId: 'outbound-alerts-heading',
    panelId: 'alerts',
    keywords: ['alert', 'notification', 'discord', 'telegram', 'webhook', 'push', 'connect'],
    accent: 'linear-gradient(140deg, var(--cui-warning), var(--cui-primary))',
  },
  {
    id: 'integrations-calendar',
    title: 'Calendar iCal feed (.ics)',
    description: 'Subscribe to upcoming movie and episode air dates',
    tab: 'integrations',
    tabLabel: 'Integrations',
    anchorId: 'calendar-feed-heading',
    panelId: 'alerts',
    keywords: ['calendar', 'ical', 'ics', 'feed', 'subscribe', 'schedule'],
    accent: 'linear-gradient(140deg, var(--cui-info), var(--cui-secondary))',
  },
  {
    id: 'integrations-media-servers',
    title: 'Jellyfin & Emby media servers',
    description: 'Library refresh tokens and external media server integrations',
    tab: 'integrations',
    tabLabel: 'Integrations',
    anchorId: 'settings-tabpanel-integrations',
    panelId: 'media',
    keywords: ['jellyfin', 'emby', 'plex', 'integration', 'media', 'server', 'token'],
    accent: 'linear-gradient(140deg, var(--cui-accent), var(--cui-info))',
  },
  {
    id: 'sources-fshare',
    title: 'Fshare catalog sources',
    description: 'Import and sync curated Fshare folder lists and search catalog',
    tab: 'sources',
    tabLabel: 'Sources',
    anchorId: 'source-fshare-title',
    panelId: 'fshare',
    keywords: ['fshare', 'folder', 'catalog', 'sources', 'sync', 'list'],
    accent: 'linear-gradient(140deg, var(--cui-danger), var(--cui-primary))',
  },
  {
    id: 'sources-prowlarr',
    title: 'Prowlarr Multi-Indexer Bridge',
    description: 'Connect Prowlarr URL and API key for unified torrent indexing',
    tab: 'sources',
    tabLabel: 'Sources',
    anchorId: 'source-prowlarr-title',
    panelId: 'prowlarr',
    keywords: ['prowlarr', 'indexer', 'tracker', 'torznab', 'sources', 'search'],
    accent: 'linear-gradient(140deg, var(--cui-warning), var(--cui-gold))',
  },
  {
    id: 'sources-stremio',
    title: 'Stremio stream & catalog addons',
    description: 'Manage Torrentio, Comet, MediaFusion, and custom addon manifests',
    tab: 'sources',
    tabLabel: 'Sources',
    anchorId: 'stremio-addons-title',
    panelId: 'stremio',
    keywords: ['stremio', 'addon', 'torrentio', 'comet', 'stream', 'manifest'],
    accent: 'linear-gradient(140deg, var(--cui-accent), var(--cui-primary))',
  },
  {
    id: 'sources-web-stream',
    title: 'Web Stream Sources',
    description: 'Authorized JSON stream endpoints, presets and encrypted headers',
    tab: 'sources',
    tabLabel: 'Sources',
    anchorId: 'source-web-stream-title',
    panelId: 'web-stream',
    keywords: ['web stream', 'json', 'preset', 'mirror', 'aes', 'headers'],
    accent: 'linear-gradient(140deg, var(--cui-info), var(--cui-secondary))',
  },
  {
    id: 'sources-nuvio',
    title: 'Nuvio',
    description: 'Trusted plugin manifests and sandboxed stream sources',
    tab: 'sources',
    tabLabel: 'Sources',
    anchorId: 'source-nuvio-title',
    panelId: 'nuvio',
    keywords: ['nuvio', 'plugin', 'manifest', 'sandbox'],
    accent: 'linear-gradient(140deg, var(--cui-info), var(--cui-secondary))',
  },
  {
    id: 'sources-youtube',
    title: 'YouTube',
    description: 'Official Data API key and stream-only source settings',
    tab: 'sources',
    tabLabel: 'Sources',
    anchorId: 'source-youtube-title',
    panelId: 'youtube',
    keywords: ['youtube', 'data api', 'api key', 'stream only'],
    accent: 'linear-gradient(140deg, var(--cui-info), var(--cui-secondary))',
  },
  {
    id: 'migration-arr',
    title: 'Migrate from Sonarr / Radarr',
    description: 'Import libraries, profiles, and root folders from existing *arr apps',
    tab: 'migration',
    tabLabel: 'Migration',
    anchorId: 'arr-migration-heading',
    keywords: ['migrate', 'migration', 'sonarr', 'radarr', 'import', 'arr'],
    accent: 'linear-gradient(140deg, var(--cui-primary), var(--cui-warning))',
  },
  {
    id: 'migration-disk',
    title: 'Existing media folders & disk scan',
    description: 'Adopt movies and series already stored on disk',
    tab: 'migration',
    tabLabel: 'Migration',
    anchorId: 'disk-adoption-heading',
    keywords: ['scan', 'disk', 'adopt', 'existing', 'folder', 'migration'],
    accent: 'linear-gradient(140deg, var(--cui-secondary), var(--cui-info))',
  },
  {
    id: 'logs-server',
    title: 'Server logs & live activity',
    description: 'Inspect service logs, errors, and recent background events',
    tab: 'logs',
    tabLabel: 'Logs',
    anchorId: 'server-logs-heading',
    keywords: ['logs', 'activity', 'debug', 'error', 'events', 'console', 'terminal'],
    accent: 'linear-gradient(140deg, var(--cui-info), var(--cui-success))',
  },
];

export function filterSettingsSearch(query: string, limit = 6): SettingsSearchTarget[] {
  const normalized = query.trim().toLowerCase();
  if (!normalized) return SETTINGS_SEARCH_INDEX.slice(0, limit);

  const scored: Array<{ target: SettingsSearchTarget; score: number }> = [];
  for (const target of SETTINGS_SEARCH_INDEX) {
    const titleLower = target.title.toLowerCase();
    const tabLower = target.tabLabel.toLowerCase();
    const descLower = target.description.toLowerCase();

    let score = 0;
    if (titleLower === normalized) score = 100;
    else if (titleLower.startsWith(normalized)) score = 80;
    else if (titleLower.includes(normalized)) score = 60;
    else if (target.keywords.some((kw) => kw.startsWith(normalized))) score = 48;
    else if (target.keywords.some((kw) => kw.includes(normalized))) score = 38;
    else if (tabLower.includes(normalized)) score = 28;
    else if (descLower.includes(normalized)) score = 20;

    if (score > 0) scored.push({ target, score });
  }

  return scored
    .sort((a, b) => b.score - a.score)
    .slice(0, limit)
    .map((entry) => entry.target);
}

export function splitHighlightSegments(text: string, query: string): HighlightSegment[] {
  const needle = query.trim();
  if (!needle) return [{ text, match: false }];

  const lowerText = text.toLowerCase();
  const lowerNeedle = needle.toLowerCase();
  const segments: HighlightSegment[] = [];
  let cursor = 0;

  while (cursor < text.length) {
    const found = lowerText.indexOf(lowerNeedle, cursor);
    if (found < 0) {
      segments.push({ text: text.slice(cursor), match: false });
      break;
    }
    if (found > cursor) {
      segments.push({ text: text.slice(cursor, found), match: false });
    }
    segments.push({ text: text.slice(found, found + needle.length), match: true });
    cursor = found + needle.length;
  }

  return segments;
}
