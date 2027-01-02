/**
 * System configuration stores (M9-10d).
 *
 * Rewired from legacy /api/settings/* endpoints to the v2 API:
 * - Downloads: GET/PUT /api/settings/downloads (section)
 * - Indexer API key: /api/auth/api-key, /api/auth/api-key/rotate
 * - Arr/Prowlarr/TorBox/Fshare: plugin-instances
 * - Metadata providers (tmdb/tvdb): plugin-instances + provider status
 * - Integration health: /api/providers/status
 * - System health: /api/health
 * - Folder sources: /api/catalog/sources (list only; import/gist stubs)
 */

import { settingsStore } from './settings';
import { derived, readable, writable, type Readable } from 'svelte/store';
import { get, post, put, del } from '$lib/api/client';
import {
  realtime,
  type RealtimeSocket,
  type SocketOptions,
  type SocketStatus,
  type TopicHandlers,
  type WebSocketLike,
} from '$lib/api/socket';
import type { PluginInstanceDto } from '$lib/api/generated/PluginInstanceDto';
import type { ProviderStatusDto } from '$lib/api/generated/ProviderStatusDto';
import type { HealthCheckDto } from '$lib/api/generated/HealthCheckDto';
import type { ApiKeyStatusResponse } from '$lib/api/generated/ApiKeyStatusResponse';
import type { ApiKeyResponse } from '$lib/api/generated/ApiKeyResponse';
import type { CreatePluginInstance } from '$lib/api/generated/CreatePluginInstance';
import type { UpdatePluginInstance } from '$lib/api/generated/UpdatePluginInstance';
import type { TestPluginSettings } from '$lib/api/generated/TestPluginSettings';
import type { FolderSourceListDto } from '$lib/api/generated/FolderSourceListDto';
import type { HealthResponse } from '$lib/api/generated/HealthResponse';

export interface DownloadSettings {
  directory: string;
  max_concurrent: number;
  segments_per_file: number;
  max_reassign_kib: number;
  auto_speed_up: boolean;
  seed_ratio_limit?: number;
  seed_time_minutes?: number;
  cleanup_staging_on_seed_stop?: boolean;
}

export interface IndexerSettings {
  enabled?: boolean;
  api_key: string;
  indexer_url: string;
}

export interface SonarrSettings {
  enabled: boolean;
  url: string;
  api_key: string;
  auto_import: boolean;
}

export interface RadarrSettings {
  enabled: boolean;
  url: string;
  api_key: string;
  auto_import: boolean;
}

export interface ProwlarrSettings {
  enabled: boolean;
  url: string;
  api_key: string;
  categories?: string | null;
  limit: number | null;
}

export interface TorBoxSettings {
  enabled: boolean;
  base_url: string;
  api_key: string;
  cache_timeout_secs: number;
  show_cached_as_source: boolean;
}

/** GET /api/settings/torbox/profile — not available in v2; always null. */
export interface TorBoxProfile {
  email: string;
  plan: string;
  status: string;
  premium_expires_at: string | null;
}

export interface MetadataProvider {
  provider: string;
  configured: boolean;
  source: string;
  maskedKey: string;
  reachable: boolean | null;
  message: string;
}

export interface IntegrationHealth {
  enabled: boolean;
  configured: boolean;
  reachable: boolean | null;
  message: string;
  checked_at: string | null;
}

export interface IntegrationStatusState {
  sonarr: IntegrationHealth | null;
  radarr: IntegrationHealth | null;
  prowlarr: IntegrationHealth | null;
  loading: boolean;
  error: string | null;
}

export type IntegrationStatusKind =
  'checking' | 'disabled' | 'unconfigured' | 'connected' | 'unreachable' | 'unknown';

export interface SystemHealth {
  status: string;
  version: string;
}

/** GET /api/settings/storage — not available in v2; always null. */
export interface StorageStatus {
  path: string;
  mounted: boolean;
  read_only: boolean;
  total_bytes: number;
  available_bytes: number;
  used_bytes: number;
  used_percent: number;
  message: string;
}

export interface LogEntry {
  timestamp: string;
  level: string;
  message: string;
}

export interface ActivityEvent {
  id: number;
  timestamp: string;
  kind: string;
  task_id: string;
  message: string;
}

export interface SaveResult {
  success: boolean;
  message?: string;
}

export interface FolderSourceImportResult {
  success: boolean;
  imported: number;
  message: string;
}

interface DownloadsSection {
  download_root: string;
  max_concurrent: number;
  speed_limit_kib: number | null;
  segments_per_file: number;
  max_reassign_kib: number;
  auto_speed_up: boolean;
  seed_ratio_limit?: number;
  seed_time_minutes?: number;
  cleanup_staging_on_seed_stop?: boolean;
}

interface GeneralSection {
  instance_name: string;
  public_url: string | null;
}

export function integrationStatusKind(
  status: IntegrationHealth | null | undefined,
  checking = false,
): IntegrationStatusKind {
  if (checking) return 'checking';
  if (!status) return 'unknown';
  if (!status.enabled) return 'disabled';
  if (!status.configured) return 'unconfigured';
  if (status.reachable === true) return 'connected';
  if (status.reachable === false) return 'unreachable';
  return 'unknown';
}

const INTEGRATION_STATUS_LABELS: Record<IntegrationStatusKind, string> = {
  checking: 'Checking',
  disabled: 'Disabled',
  unconfigured: 'Not configured',
  connected: 'Connected',
  unreachable: 'Unreachable',
  unknown: 'Unknown',
};

export function integrationStatusLabel(
  status: IntegrationHealth | null | undefined,
  checking = false,
): string {
  return INTEGRATION_STATUS_LABELS[integrationStatusKind(status, checking)];
}

const DEFAULT_TORBOX_SETTINGS: TorBoxSettings = {
  enabled: false,
  base_url: 'https://api.torbox.app/v1/api',
  api_key: '',
  cache_timeout_secs: 3,
  show_cached_as_source: true,
};

export const downloadSettings = writable<DownloadSettings>({
  directory: '/downloads',
  max_concurrent: 3,
  segments_per_file: 4,
  max_reassign_kib: 512,
  auto_speed_up: false,
  seed_ratio_limit: 1.0,
  seed_time_minutes: 0,
  cleanup_staging_on_seed_stop: true,
});

export const indexerSettings = writable<IndexerSettings>({ api_key: '', indexer_url: '' });

export const sonarrSettings = writable<SonarrSettings>({
  enabled: false,
  url: 'http://localhost:8989',
  api_key: '',
  auto_import: true,
});

export const radarrSettings = writable<RadarrSettings>({
  enabled: false,
  url: 'http://localhost:7878',
  api_key: '',
  auto_import: true,
});

export const prowlarrSettings = writable<ProwlarrSettings>({
  enabled: false,
  url: 'http://localhost:9696',
  api_key: '',
  categories: '',
  limit: 50,
});

const EMBEDDED_ARR_HEALTH: IntegrationHealth = {
  enabled: true,
  configured: true,
  reachable: true,
  message: 'Embedded in-process',
  checked_at: null,
};

export const integrationStatus = writable<IntegrationStatusState>({
  sonarr: EMBEDDED_ARR_HEALTH,
  radarr: EMBEDDED_ARR_HEALTH,
  prowlarr: null,
  loading: false,
  error: null,
});

// Embedded Sonarr-lite & Radarr-lite are always built-in and active in-process.
export const sonarrConfigured: Readable<boolean> = readable(true);
export const radarrConfigured: Readable<boolean> = readable(true);
export const arrConfigured: Readable<boolean> = readable(true);

export const torboxSettings = writable<TorBoxSettings>({ ...DEFAULT_TORBOX_SETTINGS });
export const torboxProfile = writable<TorBoxProfile | null>(null);
export const metadataProviders = writable<MetadataProvider[]>([]);
export const systemHealth = writable<SystemHealth | null>(null);
export const storageStatus = writable<StorageStatus | null>(null);
export const systemLogs = writable<LogEntry[]>([]);
export const systemActivity = writable<ActivityEvent[]>([]);
export const folderSourceUrl = writable<string>('');
export const importedFolderSources = writable<number>(0);

export const systemLoading = writable<boolean>(false);
export const systemError = writable<string | null>(null);

async function listInstances(): Promise<PluginInstanceDto[]> {
  return get<PluginInstanceDto[]>('/api/plugin-instances');
}

async function findInstance(plugin: string): Promise<PluginInstanceDto | undefined> {
  const all = await listInstances();
  return all.find((i) => i.plugin === plugin);
}

async function upsertInstance(
  plugin: string,
  name: string,
  enabled: boolean,
  settings: Record<string, unknown>,
  secrets: Record<string, string | null>,
): Promise<PluginInstanceDto> {
  const existing = await findInstance(plugin);
  if (existing) {
    const body: UpdatePluginInstance = { name, enabled, settings, secrets };
    return put<PluginInstanceDto>(`/api/plugin-instances/${encodeURIComponent(existing.id)}`, body);
  }
  const body: CreatePluginInstance = { plugin, name, enabled, settings, secrets };
  return post<PluginInstanceDto>('/api/plugin-instances', body);
}

function secretIsSet(inst: PluginInstanceDto, name: string): boolean {
  return inst.secrets.some((s) => s.name === name && s.set);
}

function statusOf(statuses: ProviderStatusDto[], plugin: string): IntegrationHealth | null {
  const s = statuses.find((x) => x.plugin === plugin);
  if (!s) return null;
  return {
    enabled: s.enabled,
    configured: true,
    reachable: s.last_check ? s.last_check.healthy : null,
    message: s.last_check?.message ?? '',
    checked_at: s.checked_at !== null ? new Date(s.checked_at).toISOString() : null,
  };
}

export async function fetchDownloadSettings(): Promise<boolean> {
  try {
    const data = await get<DownloadsSection>('/api/settings/downloads');
    downloadSettings.set({
      directory: data.download_root,
      max_concurrent: data.max_concurrent,
      segments_per_file: data.segments_per_file ?? 4,
      max_reassign_kib: data.max_reassign_kib ?? 512,
      auto_speed_up: data.auto_speed_up ?? false,
      seed_ratio_limit: data.seed_ratio_limit ?? 1.0,
      seed_time_minutes: data.seed_time_minutes ?? 0,
      cleanup_staging_on_seed_stop: data.cleanup_staging_on_seed_stop ?? true,
    });
    return true;
  } catch {
    return false;
  }
}

export async function saveDownloadSettings(settings: DownloadSettings): Promise<SaveResult> {
  try {
    const body: DownloadsSection = {
      download_root: settings.directory,
      max_concurrent: settings.max_concurrent,
      speed_limit_kib: null,
      segments_per_file: settings.segments_per_file,
      max_reassign_kib: settings.max_reassign_kib,
      auto_speed_up: settings.auto_speed_up,
      ...(settings.seed_ratio_limit !== undefined
        ? { seed_ratio_limit: settings.seed_ratio_limit }
        : {}),
      ...(settings.seed_time_minutes !== undefined
        ? { seed_time_minutes: settings.seed_time_minutes }
        : {}),
      ...(settings.cleanup_staging_on_seed_stop !== undefined
        ? { cleanup_staging_on_seed_stop: settings.cleanup_staging_on_seed_stop }
        : {}),
    };
    await put<DownloadsSection>('/api/settings/downloads', body);
    downloadSettings.set(settings);
    return { success: true, message: 'Download settings saved.' };
  } catch (err) {
    return { success: false, message: err instanceof Error ? err.message : 'Failed to save.' };
  }
}

export async function fetchIndexerSettings(): Promise<boolean> {
  try {
    const [keyStatus, general] = await Promise.all([
      get<ApiKeyStatusResponse>('/api/auth/api-key'),
      get<GeneralSection>('/api/settings/general'),
    ]);
    const base = general.public_url ? general.public_url.replace(/\/+$/, '') : '';
    indexerSettings.set({
      enabled: keyStatus.is_set,
      api_key: '',
      indexer_url: base ? `${base}/newznab/api` : '',
    });
    return true;
  } catch {
    return false;
  }
}

export async function generateIndexerApiKey(): Promise<string | null> {
  try {
    const res = await post<ApiKeyResponse>('/api/auth/api-key/rotate');
    indexerSettings.update((s) => ({ ...s, enabled: true, api_key: res.api_key }));
    return res.api_key;
  } catch {
    return null;
  }
}

function sonarrFromInstance(inst: PluginInstanceDto): SonarrSettings {
  return {
    enabled: inst.enabled,
    url: String(inst.settings.url ?? 'http://localhost:8989'),
    api_key: '',
    auto_import: true,
  };
}

export async function fetchSonarrSettings(): Promise<boolean> {
  try {
    const inst = await findInstance('sonarr');
    sonarrSettings.set(
      inst
        ? sonarrFromInstance(inst)
        : { enabled: false, url: 'http://localhost:8989', api_key: '', auto_import: true },
    );
    return true;
  } catch {
    return false;
  }
}

export async function saveSonarrSettings(settings: SonarrSettings): Promise<SaveResult> {
  try {
    await upsertInstance(
      'sonarr',
      'Sonarr',
      settings.enabled,
      { url: settings.url },
      { api_key: settings.api_key || null },
    );
    await refreshIntegrationState();
    return { success: true, message: 'Sonarr settings saved.' };
  } catch (err) {
    return { success: false, message: err instanceof Error ? err.message : 'Failed to save.' };
  }
}

export async function testSonarrConnection(settings: SonarrSettings): Promise<SaveResult> {
  try {
    const body: TestPluginSettings = {
      settings: { url: settings.url },
      secrets: { api_key: settings.api_key },
    };
    const check = await post<HealthCheckDto>('/api/plugins/sonarr/test', body);
    return { success: check.healthy, message: check.message };
  } catch (err) {
    return { success: false, message: err instanceof Error ? err.message : 'Connection failed.' };
  }
}

function radarrFromInstance(inst: PluginInstanceDto): RadarrSettings {
  return {
    enabled: inst.enabled,
    url: String(inst.settings.url ?? 'http://localhost:7878'),
    api_key: '',
    auto_import: true,
  };
}

export async function fetchRadarrSettings(): Promise<boolean> {
  try {
    const inst = await findInstance('radarr');
    radarrSettings.set(
      inst
        ? radarrFromInstance(inst)
        : { enabled: false, url: 'http://localhost:7878', api_key: '', auto_import: true },
    );
    return true;
  } catch {
    return false;
  }
}

export async function saveRadarrSettings(settings: RadarrSettings): Promise<SaveResult> {
  try {
    await upsertInstance(
      'radarr',
      'Radarr',
      settings.enabled,
      { url: settings.url },
      { api_key: settings.api_key || null },
    );
    await refreshIntegrationState();
    return { success: true, message: 'Radarr settings saved.' };
  } catch (err) {
    return { success: false, message: err instanceof Error ? err.message : 'Failed to save.' };
  }
}

export async function testRadarrConnection(settings: RadarrSettings): Promise<SaveResult> {
  try {
    const body: TestPluginSettings = {
      settings: { url: settings.url },
      secrets: { api_key: settings.api_key },
    };
    const check = await post<HealthCheckDto>('/api/plugins/radarr/test', body);
    return { success: check.healthy, message: check.message };
  } catch (err) {
    return { success: false, message: err instanceof Error ? err.message : 'Connection failed.' };
  }
}

function prowlarrFromInstance(inst: PluginInstanceDto): ProwlarrSettings {
  return {
    enabled: inst.enabled,
    url: String(inst.settings.url ?? 'http://localhost:9696'),
    api_key: '',
    categories: inst.settings.categories != null ? String(inst.settings.categories) : '',
    limit: typeof inst.settings.limit === 'number' ? inst.settings.limit : 50,
  };
}

export async function fetchProwlarrSettings(): Promise<boolean> {
  try {
    const inst = await findInstance('prowlarr');
    prowlarrSettings.set(
      inst
        ? prowlarrFromInstance(inst)
        : { enabled: false, url: 'http://localhost:9696', api_key: '', categories: '', limit: 50 },
    );
    return true;
  } catch {
    return false;
  }
}

export async function saveProwlarrSettings(settings: ProwlarrSettings): Promise<SaveResult> {
  try {
    await upsertInstance(
      'prowlarr',
      'Prowlarr',
      settings.enabled,
      { url: settings.url, limit: settings.limit, categories: settings.categories || null },
      { api_key: settings.api_key || null },
    );
    await refreshIntegrationState();
    return { success: true, message: 'Prowlarr settings saved.' };
  } catch (err) {
    return { success: false, message: err instanceof Error ? err.message : 'Failed to save.' };
  }
}

export async function testProwlarrConnection(settings: ProwlarrSettings): Promise<SaveResult> {
  try {
    const body: TestPluginSettings = {
      settings: {
        url: settings.url,
        limit: settings.limit,
        categories: settings.categories || null,
      },
      secrets: { api_key: settings.api_key },
    };
    const check = await post<HealthCheckDto>('/api/plugins/prowlarr/test', body);
    return { success: check.healthy, message: check.message };
  } catch (err) {
    return { success: false, message: err instanceof Error ? err.message : 'Connection failed.' };
  }
}

export async function fetchIntegrationStatus(): Promise<boolean> {
  integrationStatus.update((s) => ({ ...s, loading: true, error: null }));
  try {
    const statuses = await get<ProviderStatusDto[]>('/api/providers/status');
    settingsStore.applyProviderStatuses(statuses);
    integrationStatus.set({
      sonarr: statusOf(statuses, 'sonarr') ?? EMBEDDED_ARR_HEALTH,
      radarr: statusOf(statuses, 'radarr') ?? EMBEDDED_ARR_HEALTH,
      prowlarr: statusOf(statuses, 'prowlarr'),
      loading: false,
      error: null,
    });
    return true;
  } catch {
    integrationStatus.set({
      sonarr: null,
      radarr: null,
      prowlarr: null,
      loading: false,
      error: 'Integration status unavailable',
    });
    return false;
  }
}

export async function fetchIntegrationConfiguration(): Promise<boolean> {
  try {
    const instances = await listInstances();
    const sonarr = instances.find((i) => i.plugin === 'sonarr');
    const radarr = instances.find((i) => i.plugin === 'radarr');
    const prowlarr = instances.find((i) => i.plugin === 'prowlarr');
    sonarrSettings.set(
      sonarr
        ? sonarrFromInstance(sonarr)
        : { enabled: false, url: 'http://localhost:8989', api_key: '', auto_import: true },
    );
    radarrSettings.set(
      radarr
        ? radarrFromInstance(radarr)
        : { enabled: false, url: 'http://localhost:7878', api_key: '', auto_import: true },
    );
    prowlarrSettings.set(
      prowlarr
        ? prowlarrFromInstance(prowlarr)
        : { enabled: false, url: 'http://localhost:9696', api_key: '', categories: '', limit: 50 },
    );
    return true;
  } catch {
    return false;
  }
}

export async function refreshIntegrationState(): Promise<boolean> {
  integrationStatus.update((s) => ({ ...s, loading: true, error: null }));
  const [instResult, statusResult] = await Promise.allSettled([
    listInstances(),
    get<ProviderStatusDto[]>('/api/providers/status'),
  ]);
  let configured = false;
  if (instResult.status === 'fulfilled') {
    const instances = instResult.value;
    const sonarr = instances.find((i) => i.plugin === 'sonarr');
    const radarr = instances.find((i) => i.plugin === 'radarr');
    const prowlarr = instances.find((i) => i.plugin === 'prowlarr');
    sonarrSettings.set(
      sonarr
        ? sonarrFromInstance(sonarr)
        : { enabled: false, url: 'http://localhost:8989', api_key: '', auto_import: true },
    );
    radarrSettings.set(
      radarr
        ? radarrFromInstance(radarr)
        : { enabled: false, url: 'http://localhost:7878', api_key: '', auto_import: true },
    );
    prowlarrSettings.set(
      prowlarr
        ? prowlarrFromInstance(prowlarr)
        : { enabled: false, url: 'http://localhost:9696', api_key: '', categories: '', limit: 50 },
    );
    configured = true;
  }
  if (statusResult.status === 'fulfilled') {
    const statuses = statusResult.value;
    integrationStatus.set({
      sonarr: statusOf(statuses, 'sonarr') ?? EMBEDDED_ARR_HEALTH,
      radarr: statusOf(statuses, 'radarr') ?? EMBEDDED_ARR_HEALTH,
      prowlarr: statusOf(statuses, 'prowlarr'),
      loading: false,
      error: null,
    });
  } else {
    integrationStatus.set({
      sonarr: null,
      radarr: null,
      prowlarr: null,
      loading: false,
      error: 'Integration status unavailable',
    });
  }
  return configured;
}

interface RealtimeSocketInternals {
  readonly options?: SocketOptions;
  socket?: WebSocketLike | null;
  timer?: unknown;
  delayMs?: number;
}

const realtimeStatusWritable = writable<SocketStatus>('idle');
let monitoredSocket: RealtimeSocket | null = null;

/**
 * Hooks `onStatus` on the shared `realtime()` instance without opening a second
 * socket or starting any timer. Safe when tests pass a minimal fake subscriber.
 */
export function ensureRealtimeStatusSync(target: RealtimeSocket = realtime()): void {
  if (monitoredSocket === target) return;
  const internal = target as unknown as RealtimeSocketInternals;
  if (!internal.options || typeof internal.options !== 'object') return;
  monitoredSocket = target;

  const initial: SocketStatus =
    internal.socket?.readyState === 1
      ? 'open'
      : internal.socket != null
        ? 'connecting'
        : internal.timer != null
          ? 'waiting'
          : 'idle';
  realtimeStatusWritable.set(initial);

  const prevOnStatus = internal.options.onStatus;
  internal.options.onStatus = (next: SocketStatus) => {
    realtimeStatusWritable.set(next);
    prevOnStatus?.(next);
  };
}

export const realtimeStatus: Readable<SocketStatus> = {
  subscribe(run, invalidate) {
    if (typeof window !== 'undefined') ensureRealtimeStatusSync();
    return realtimeStatusWritable.subscribe(run, invalidate);
  },
};

export const isRealtimeConnected = derived(realtimeStatus, ($status) => $status === 'open');

export const realtimeConnectionIndicator = derived(realtimeStatus, ($status) => {
  switch ($status) {
    case 'open':
      return { text: 'Connected', status: $status };
    case 'connecting':
      return { text: 'Connecting…', status: $status };
    case 'waiting':
      return { text: 'Reconnecting…', status: $status };
    case 'idle':
    default:
      return { text: 'Disconnected', status: $status };
  }
});

/**
 * Triggers an immediate reconnect attempt on the single shared `realtime()`
 * socket when disconnected or waiting on exponential backoff.
 */
export function reconnectRealtime(): void {
  const rt = realtime();
  ensureRealtimeStatusSync(rt);
  const internal = rt as unknown as RealtimeSocketInternals;
  if (internal.socket == null && internal.timer != null && internal.options) {
    internal.options.clearTimer(internal.timer);
    internal.timer = null;
    internal.delayMs = internal.options.initialDelayMs;
  }
  const noop: TopicHandlers = { onEvents: () => {}, onResync: () => {} };
  const stop = rt.subscribe('acquisition', noop);
  stop();
}

export interface RealtimeSubscriber {
  subscribe(topic: string, handlers: TopicHandlers): () => void;
}

let integrationSyncStarted = false;
let integrationSyncStops: Array<() => void> = [];

export function stopIntegrationStatusSync(): void {
  for (const stop of integrationSyncStops) stop();
  integrationSyncStops = [];
  integrationSyncStarted = false;
}

export function initIntegrationStatusSync(socket?: RealtimeSubscriber): () => void {
  if (integrationSyncStarted) return stopIntegrationStatusSync;
  integrationSyncStarted = true;

  const sub = socket ?? realtime();
  if (!socket) ensureRealtimeStatusSync(sub as RealtimeSocket);

  integrationSyncStops = [
    sub.subscribe('settings', {
      onEvents: (items) => {
        if (
          items.some(
            (item) =>
              item.event.kind === 'settings_changed' && item.event.section === 'plugin_instances',
          )
        ) {
          void refreshIntegrationState();
        }
      },
      onResync: () => {
        void refreshIntegrationState();
      },
    }),
    sub.subscribe('provider', {
      onEvents: () => {
        void fetchIntegrationStatus();
      },
      onResync: () => {
        void fetchIntegrationStatus();
      },
    }),
  ];

  return stopIntegrationStatusSync;
}

export async function fetchTorBoxSettings(): Promise<void> {
  try {
    const inst = await findInstance('torbox');
    if (inst) {
      torboxSettings.set({
        enabled: inst.enabled,
        base_url: DEFAULT_TORBOX_SETTINGS.base_url,
        api_key: '',
        cache_timeout_secs: DEFAULT_TORBOX_SETTINGS.cache_timeout_secs,
        show_cached_as_source: DEFAULT_TORBOX_SETTINGS.show_cached_as_source,
      });
    }
  } catch {
    // keep defaults
  }
}

/** Not available in v2. */
export async function fetchTorBoxProfile(): Promise<void> {
  torboxProfile.set(null);
}

export async function saveTorBoxSettings(settings: TorBoxSettings): Promise<SaveResult> {
  try {
    await upsertInstance(
      'torbox',
      'TorBox',
      settings.enabled,
      {},
      { api_key: settings.api_key || null },
    );
    torboxSettings.set(settings);
    return { success: true, message: 'TorBox settings saved.' };
  } catch (err) {
    return { success: false, message: err instanceof Error ? err.message : 'Failed to save.' };
  }
}

export async function testTorBoxConnection(settings: TorBoxSettings): Promise<SaveResult> {
  try {
    const body: TestPluginSettings = { settings: {}, secrets: { api_key: settings.api_key } };
    const check = await post<HealthCheckDto>('/api/plugins/torbox/test', body);
    return { success: check.healthy, message: check.message };
  } catch (err) {
    return { success: false, message: err instanceof Error ? err.message : 'Connection failed.' };
  }
}

export async function clearTorBoxSettings(): Promise<SaveResult> {
  try {
    const inst = await findInstance('torbox');
    if (inst) await del(`/api/plugin-instances/${encodeURIComponent(inst.id)}`);
    torboxSettings.set({ ...DEFAULT_TORBOX_SETTINGS });
    torboxProfile.set(null);
    return { success: true, message: 'TorBox configuration removed.' };
  } catch (err) {
    return { success: false, message: err instanceof Error ? err.message : 'Failed to clear.' };
  }
}

export async function fetchMetadataProviders(): Promise<boolean> {
  try {
    const [instances, statuses] = await Promise.all([
      listInstances(),
      get<ProviderStatusDto[]>('/api/providers/status'),
    ]);
    metadataProviders.set(
      (['tmdb', 'tvdb'] as const).map((plugin) => {
        const inst = instances.find((i) => i.plugin === plugin);
        const status = statuses.find((s) => s.plugin === plugin);
        const keySet = inst ? secretIsSet(inst, 'api_key') : false;
        return {
          provider: plugin,
          configured: keySet,
          source: inst ? 'instance' : 'none',
          maskedKey: keySet ? '••••••••' : '',
          reachable: status?.last_check ? status.last_check.healthy : null,
          message: status?.last_check?.message ?? '',
        };
      }),
    );
    return true;
  } catch {
    return false;
  }
}

export async function testMetadataProvider(provider: string, apiKey?: string): Promise<SaveResult> {
  try {
    const secrets: Record<string, string> = {};
    if (apiKey?.trim()) secrets.api_key = apiKey.trim();
    const body: TestPluginSettings = { settings: {}, secrets };
    const check = await post<HealthCheckDto>(
      `/api/plugins/${encodeURIComponent(provider)}/test`,
      body,
    );
    const result = { success: check.healthy, message: check.message };
    metadataProviders.update((rows) =>
      rows.map((row) =>
        row.provider === provider
          ? { ...row, reachable: result.success, message: result.message }
          : row,
      ),
    );
    return result;
  } catch (err) {
    return { success: false, message: err instanceof Error ? err.message : 'Network error.' };
  }
}

export async function saveMetadataProvider(provider: string, apiKey: string): Promise<SaveResult> {
  try {
    await upsertInstance(
      provider,
      provider.toUpperCase(),
      true,
      {},
      { api_key: apiKey.trim() || null },
    );
    await fetchMetadataProviders();
    return { success: true, message: `${provider.toUpperCase()} API key saved.` };
  } catch (err) {
    return { success: false, message: err instanceof Error ? err.message : 'Failed to save.' };
  }
}

export async function fetchSystemHealth(): Promise<boolean> {
  try {
    const data = await get<HealthResponse>('/api/health');
    systemHealth.set({ status: data.status, version: data.version });
    return true;
  } catch {
    return false;
  }
}

/** Not available in v2. */
export async function fetchStorageStatus(): Promise<boolean> {
  storageStatus.set(null);
  return true;
}

let logsClearedAt: string | null = null;

/** Not available in v2. */
export async function fetchLogs(_lines: number = 50): Promise<void> {
  systemLogs.set([]);
}

export function clearLogs(): void {
  logsClearedAt = new Date().toISOString();
  systemLogs.set([]);
}

/** Not available in v2. */
export async function fetchActivity(_limit: number = 50): Promise<void> {
  systemActivity.set([]);
}

export async function fetchFolderSourceConfig(): Promise<boolean> {
  try {
    const data = await get<FolderSourceListDto>('/api/catalog/sources');
    importedFolderSources.set(data.sources.length);
    folderSourceUrl.set('');
    return true;
  } catch {
    return false;
  }
}

/** Not available in v2. */
export async function saveFolderSourceConfig(_gistUrl: string): Promise<SaveResult> {
  return { success: false, message: 'Not available in this build.' };
}

/** Not available in v2. */
export async function importFolderSources(_sourceText: string): Promise<FolderSourceImportResult> {
  return { success: false, imported: 0, message: 'Not available in this build.' };
}

export const systemStore = {
  fetchDownloadSettings,
  saveDownloadSettings,
  fetchIndexerSettings,
  generateIndexerApiKey,
  fetchSonarrSettings,
  saveSonarrSettings,
  testSonarrConnection,
  fetchRadarrSettings,
  saveRadarrSettings,
  testRadarrConnection,
  fetchProwlarrSettings,
  fetchIntegrationStatus,
  fetchIntegrationConfiguration,
  refreshIntegrationState,
  initIntegrationStatusSync,
  stopIntegrationStatusSync,
  ensureRealtimeStatusSync,
  reconnectRealtime,
  saveProwlarrSettings,
  testProwlarrConnection,
  fetchTorBoxSettings,
  fetchTorBoxProfile,
  saveTorBoxSettings,
  testTorBoxConnection,
  clearTorBoxSettings,
  fetchMetadataProviders,
  testMetadataProvider,
  saveMetadataProvider,
  fetchSystemHealth,
  fetchStorageStatus,
  fetchLogs,
  clearLogs,
  fetchActivity,
  fetchFolderSourceConfig,
  saveFolderSourceConfig,
  importFolderSources,
};
