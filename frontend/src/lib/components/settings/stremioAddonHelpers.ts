import type { PluginInstanceDto } from '$lib/api/generated/PluginInstanceDto';
import type { StremioManifestPreviewDto } from '$lib/api/generated/StremioManifestPreviewDto';

export interface StremioAddonView {
  id: string;
  manifestId: string;
  name: string;
  version: string | null;
  description: string | null;
  logo: string | null;
  background: string | null;
  resources: string[];
  types: string[];
  idPrefixes: string[];
  catalogCount: number;
  configurable: boolean;
  configurationRequired: boolean;
  hasCustomConfig: boolean;
  transportHost: string | null;
  configureUrl: string | null;
  priority: number | null;
  enabled: boolean;
  isLegacyUnsynced: boolean;
}

export interface StremioPreset {
  name: string;
  manifestId: string;
  url: string;
  configureUrl: string;
  tagline: string;
  debridRecommended: boolean;
}

export interface CapabilityPill {
  key: string;
  label: string;
  tone: 'primary' | 'secondary' | 'accent' | 'neutral';
}

export interface DebridConfigStatus {
  kind: 'configured' | 'required' | 'base' | 'ready';
  label: string;
  advisory: string | null;
  configureUrl: string | null;
}

export const STREMIO_PRESETS: readonly StremioPreset[] = [
  {
    name: 'Torrentio',
    manifestId: 'com.stremio.torrentio.addon',
    url: 'https://torrentio.strem.fun/manifest.json',
    configureUrl: 'https://torrentio.strem.fun/configure',
    tagline: 'Multi-tracker streams + TorBox / RD / AD instant cache',
    debridRecommended: true,
  },
  {
    name: 'Comet',
    manifestId: 'stremio.addons.mediafusion|comet',
    url: 'https://comet.elfhosted.com/manifest.json',
    configureUrl: 'https://comet.elfhosted.com/configure',
    tagline: 'Fast Debrid cache indexer & anime stream resolver',
    debridRecommended: true,
  },
  {
    name: 'MediaFusion',
    manifestId: 'org.stremio.mediafusion',
    url: 'https://mediafusion.elfhosted.com/manifest.json',
    configureUrl: 'https://mediafusion.elfhosted.com/configure',
    tagline: 'Universal torrents, Debrid streams & global catalogs',
    debridRecommended: true,
  },
  {
    name: 'StremThru',
    manifestId: 'izi.stremthru.torz',
    url: 'https://stremthru.elfhosted.com/stremio/torz/manifest.json',
    configureUrl: 'https://stremthru.elfhosted.com/stremio/torz/configure',
    tagline: 'Crowd-cached Torznab & multi-Debrid swarm bridge',
    debridRecommended: true,
  },
  {
    name: 'Jackettio',
    manifestId: 'community.aymene69.jackettio',
    url: 'https://jackettio.elfhosted.com/manifest.json',
    configureUrl: 'https://jackettio.elfhosted.com/configure',
    tagline: 'Jackett indexers resolved straight through Debrid',
    debridRecommended: true,
  },
] as const;

const KNOWN_DEBRID_CAPABLE_HOSTS = [
  'torrentio.strem.fun',
  'comet.elfhosted.com',
  'mediafusion.elfhosted.com',
  'stremthru.elfhosted.com',
  'jackettio.elfhosted.com',
];

/**
 * Normalizes a Stremio addon URL (`https://...` or `stremio://...`, case-insensitive)
 * into a canonical `https://.../manifest.json` URL. Returns `null` if invalid or non-HTTPS.
 */
export function normalizeStremioInstallUrl(raw: string): string | null {
  const trimmed = raw.trim();
  if (!trimmed) return null;

  const candidate = /^stremio:\/\//i.test(trimmed)
    ? `https://${trimmed.slice('stremio://'.length).replace(/^\/+/, '')}`
    : trimmed;

  let parsed: URL;
  try {
    parsed = new URL(candidate);
  } catch {
    return null;
  }

  if (
    parsed.protocol !== 'https:' ||
    Boolean(parsed.username) ||
    Boolean(parsed.password) ||
    !parsed.hostname
  ) {
    return null;
  }

  const cleanPath = parsed.pathname.replace(/\/+$/, '');
  const basePath = cleanPath.endsWith('/manifest.json')
    ? cleanPath.slice(0, -'/manifest.json'.length)
    : cleanPath;
  parsed.pathname = `${basePath}/manifest.json`;
  parsed.hash = '';
  return parsed.toString();
}

export function isValidStremioInstallUrl(raw: string): boolean {
  return normalizeStremioInstallUrl(raw) !== null;
}

/**
 * Detects whether an install URL carries a path segment before `/manifest.json`
 * or query parameters (where Torrentio/Comet/MediaFusion/StremThru encode Debrid config).
 */
export function hasCustomConfigInInstallUrl(raw: string): boolean {
  const normalized = normalizeStremioInstallUrl(raw);
  if (!normalized) return false;
  try {
    const parsed = new URL(normalized);
    const trimmedPath = parsed.pathname.replace(/^\/+|\/+$/g, '');
    return trimmedPath.includes('/') || parsed.search.length > 1;
  } catch {
    return false;
  }
}

/**
 * Extracts a safe `host` (or `host:port`) display label, never returning path or query tokens.
 */
export function safeTransportHost(rawUrlOrHost: string | null | undefined): string | null {
  if (!rawUrlOrHost) return null;
  const trimmed = rawUrlOrHost.trim();
  if (!trimmed) return null;
  if (/^[a-z0-9.-]+(?::\d+)?$/i.test(trimmed) && trimmed.includes('.')) {
    return trimmed.toLowerCase();
  }
  const normalized = normalizeStremioInstallUrl(trimmed);
  if (normalized) {
    try {
      return new URL(normalized).host.toLowerCase();
    } catch {
      return null;
    }
  }
  try {
    const parsed = new URL(trimmed);
    return parsed.host ? parsed.host.toLowerCase() : null;
  } catch {
    return null;
  }
}

/**
 * Parses a JSON array or JSON-encoded string array from `PluginInstanceDto.settings`.
 */
export function parseStringListSetting(value: unknown): string[] {
  let rawItems: unknown[] = [];
  if (Array.isArray(value)) {
    rawItems = value;
  } else if (typeof value === 'string' && value.trim()) {
    try {
      const parsed = JSON.parse(value);
      if (Array.isArray(parsed)) rawItems = parsed;
    } catch {
      return [];
    }
  }

  const seen = new Set<string>();
  const out: string[] = [];
  for (const item of rawItems) {
    if (typeof item !== 'string') continue;
    const clean = item.trim();
    if (clean && !seen.has(clean)) {
      seen.add(clean);
      out.push(clean);
    }
  }
  return out;
}

function readCleanString(value: unknown): string | null {
  if (typeof value !== 'string') return null;
  const trimmed = value.trim();
  return trimmed ? trimmed : null;
}

function readSafeHttpsUrl(value: unknown): string | null {
  const str = readCleanString(value);
  if (!str) return null;
  try {
    const parsed = new URL(str);
    if (parsed.protocol !== 'https:' || parsed.username || parsed.password || !parsed.hostname) {
      return null;
    }
    return parsed.toString();
  } catch {
    return null;
  }
}

function readNumberSetting(value: unknown): number | null {
  if (typeof value === 'number' && Number.isFinite(value)) return value;
  if (typeof value === 'string' && value.trim()) {
    const parsed = Number(value);
    if (Number.isFinite(parsed)) return parsed;
  }
  return null;
}

function looksLikeUrl(text: string): boolean {
  return /^https?:\/\//i.test(text.trim()) || /^stremio:\/\//i.test(text.trim());
}

/**
 * Converts a stored `PluginInstanceDto` into a rich `StremioAddonView` and detects
 * legacy pre-enrichment records (such as `"https://torrentio.strem.fun"` with no metadata)
 * so the UI can run a one-shot background manifest sync.
 */
export function instanceToStremioAddon(inst: PluginInstanceDto): StremioAddonView {
  const settings = inst.settings ?? {};
  const rawManifestId = readCleanString(settings.manifest_id) ?? inst.name;
  const rawName = readCleanString(inst.name) ?? readCleanString(settings.name) ?? rawManifestId;
  const version = readCleanString(settings.version);
  const description = readCleanString(settings.description);
  const logo = readSafeHttpsUrl(settings.logo);
  const background = readSafeHttpsUrl(settings.background);
  const resources = parseStringListSetting(settings.resources);
  const types = parseStringListSetting(settings.types);
  const idPrefixes = parseStringListSetting(settings.id_prefixes);
  const catalogCount = Math.max(0, Math.trunc(readNumberSetting(settings.catalog_count) ?? 0));
  const configurable = settings.configurable === true;
  const configurationRequired = settings.configuration_required === true;
  const hasCustomConfig = settings.has_custom_config === true;
  const priority = readNumberSetting(settings.priority);

  const transportHost =
    safeTransportHost(readCleanString(settings.transport_host)) ??
    (looksLikeUrl(rawManifestId) ? safeTransportHost(rawManifestId) : null) ??
    (looksLikeUrl(rawName) ? safeTransportHost(rawName) : null);

  const explicitConfigure = readSafeHttpsUrl(settings.configure_url);
  const fallbackConfigure =
    !explicitConfigure &&
    transportHost &&
    (configurable ||
      configurationRequired ||
      KNOWN_DEBRID_CAPABLE_HOSTS.includes(transportHost.toLowerCase()))
      ? `https://${transportHost}/configure`
      : null;

  const isLegacyUnsynced =
    looksLikeUrl(rawName) ||
    looksLikeUrl(rawManifestId) ||
    (version === null && resources.length === 0 && types.length === 0);

  const displayName = looksLikeUrl(rawName) ? (transportHost ?? rawName) : rawName;

  return {
    id: inst.id,
    manifestId: rawManifestId,
    name: displayName,
    version,
    description,
    logo,
    background,
    resources,
    types,
    idPrefixes,
    catalogCount,
    configurable,
    configurationRequired,
    hasCustomConfig,
    transportHost,
    configureUrl: explicitConfigure ?? fallbackConfigure,
    priority,
    enabled: inst.enabled,
    isLegacyUnsynced,
  };
}

/**
 * Builds a `PluginDescriptor`-compatible non-secret `settings` payload from a
 * `StremioManifestPreviewDto` for `POST /api/plugin-instances`.
 */
export function previewToSettingsPayload(
  preview: StremioManifestPreviewDto,
  priority?: number,
): Record<string, unknown> {
  const payload: Record<string, unknown> = {
    manifest_id: preview.manifest_id,
    name: preview.name,
    resources: JSON.stringify(preview.resources),
    types: JSON.stringify(preview.types),
    id_prefixes: JSON.stringify(preview.id_prefixes),
    catalog_count: preview.catalog_count,
    configurable: preview.configurable,
    configuration_required: preview.configuration_required,
    has_custom_config: preview.has_custom_config,
    transport_host: preview.transport_host,
  };
  if (preview.version) payload.version = preview.version;
  if (preview.description) payload.description = preview.description;
  if (preview.logo) payload.logo = preview.logo;
  if (preview.background) payload.background = preview.background;
  if (preview.configure_url) payload.configure_url = preview.configure_url;
  if (typeof priority === 'number' && Number.isFinite(priority)) {
    payload.priority = priority;
  }
  return payload;
}

/**
 * Sorts Stremio addons by persisted numeric `priority` while preserving relative order for ties.
 */
export function sortStremioAddons(addons: readonly StremioAddonView[]): StremioAddonView[] {
  return addons
    .map((addon, index) => ({ addon, index }))
    .sort((a, b) => {
      const pa = a.addon.priority ?? Number.MAX_SAFE_INTEGER;
      const pb = b.addon.priority ?? Number.MAX_SAFE_INTEGER;
      if (pa !== pb) return pa - pb;
      return a.index - b.index;
    })
    .map((entry) => entry.addon);
}

export function isStremioPresetInstalled(
  preset: StremioPreset,
  addons: readonly StremioAddonView[],
): boolean {
  const targetName = preset.name.toLowerCase();
  const targetId = preset.manifestId.toLowerCase();
  return addons.some(
    (addon) =>
      addon.name.toLowerCase().includes(targetName) || addon.manifestId.toLowerCase() === targetId,
  );
}

export function reorderAddonList(
  addons: readonly StremioAddonView[],
  addonId: string,
  offset: number,
): { reordered: StremioAddonView[]; changedIds: [string, string] } | null {
  const index = addons.findIndex((item) => item.id === addonId);
  const target = index + offset;
  if (index < 0 || target < 0 || target >= addons.length) return null;
  const copy = [...addons];
  [copy[index], copy[target]] = [copy[target], copy[index]];
  return {
    reordered: copy.map((item, idx) => ({ ...item, priority: idx })),
    changedIds: [copy[index].id, copy[target].id],
  };
}

const RESOURCE_LABELS: Record<string, { label: string; tone: CapabilityPill['tone'] }> = {
  stream: { label: 'Stream', tone: 'primary' },
  subtitles: { label: 'Subtitles', tone: 'secondary' },
  catalog: { label: 'Catalogs', tone: 'accent' },
  meta: { label: 'Meta', tone: 'neutral' },
  addon_catalog: { label: 'Addon Directory', tone: 'neutral' },
};

export function formatResourcePills(
  resources: readonly string[],
  catalogCount = 0,
): CapabilityPill[] {
  const list = resources.length > 0 ? resources : ['stream'];
  const seen = new Set<string>();
  const pills: CapabilityPill[] = [];

  for (const raw of list) {
    const key = raw.trim().toLowerCase();
    if (!key || seen.has(key)) continue;
    seen.add(key);

    if (key === 'catalog') {
      pills.push({
        key,
        label: catalogCount > 0 ? `Catalogs (${catalogCount})` : 'Catalogs',
        tone: 'accent',
      });
      continue;
    }

    const mapped = RESOURCE_LABELS[key];
    pills.push({
      key,
      label: mapped ? mapped.label : titleCaseToken(key),
      tone: mapped ? mapped.tone : 'neutral',
    });
  }
  return pills;
}

const MEDIA_TYPE_LABELS: Record<string, string> = {
  movie: 'Movie',
  series: 'Series',
  anime: 'Anime',
  tv: 'Live TV',
  channel: 'Channel',
  other: 'Other',
};

export function formatMediaTypePills(types: readonly string[]): CapabilityPill[] {
  const seen = new Set<string>();
  const pills: CapabilityPill[] = [];
  for (const raw of types) {
    const key = raw.trim().toLowerCase();
    if (!key || seen.has(key)) continue;
    seen.add(key);
    pills.push({
      key,
      label: MEDIA_TYPE_LABELS[key] ?? titleCaseToken(key),
      tone: key === 'movie' || key === 'series' || key === 'anime' ? 'neutral' : 'neutral',
    });
  }
  return pills;
}

export function formatIdPrefixPills(idPrefixes: readonly string[]): CapabilityPill[] {
  const seen = new Set<string>();
  const pills: CapabilityPill[] = [];
  for (const raw of idPrefixes) {
    const normalized = raw.trim().toLowerCase().replace(/:+$/, '');
    if (!normalized) continue;
    let key = normalized;
    let label = raw.trim();
    if (normalized === 'tt' || normalized === 'imdb') {
      key = 'tt';
      label = 'IMDb tt';
    } else if (normalized === 'tmdb') {
      key = 'tmdb';
      label = 'TMDB';
    } else if (normalized === 'kitsu') {
      key = 'kitsu';
      label = 'Kitsu';
    } else if (normalized === 'tvdb') {
      key = 'tvdb';
      label = 'TVDB';
    } else if (normalized === 'anilist') {
      key = 'anilist';
      label = 'AniList';
    } else if (normalized === 'mal') {
      key = 'mal';
      label = 'MAL';
    }
    if (seen.has(key)) continue;
    seen.add(key);
    pills.push({ key, label, tone: 'neutral' });
  }
  return pills;
}

/**
 * Evaluates whether a Stremio addon has a Debrid/custom config segment or needs configuration.
 */
export function getDebridConfigStatus(input: {
  configurable: boolean;
  configurationRequired: boolean;
  hasCustomConfig: boolean;
  transportHost?: string | null;
  configureUrl?: string | null;
}): DebridConfigStatus {
  const host = input.transportHost?.toLowerCase() ?? '';
  const isKnownDebridAddon = KNOWN_DEBRID_CAPABLE_HOSTS.includes(host);
  const configureUrl =
    input.configureUrl ??
    (host && (input.configurable || input.configurationRequired || isKnownDebridAddon)
      ? `https://${host}/configure`
      : null);

  if (input.hasCustomConfig) {
    return {
      kind: 'configured',
      label: 'Debrid Configured',
      advisory: null,
      configureUrl,
    };
  }

  if (input.configurationRequired) {
    return {
      kind: 'required',
      label: 'Config Required · Configure Debrid',
      advisory:
        'This addon requires configuration before it returns streams. Open its Configure page, connect TorBox or your Debrid API key, then paste the generated install URL here.',
      configureUrl,
    };
  }

  if (input.configurable || isKnownDebridAddon) {
    return {
      kind: 'base',
      label: 'Base Manifest · Configure Debrid',
      advisory:
        'Using unconfigured base defaults (P2P torrents only). Open Configure to attach your TorBox / Real-Debrid key for instant cached streams.',
      configureUrl,
    };
  }

  return {
    kind: 'ready',
    label: 'Direct Manifest',
    advisory: null,
    configureUrl: null,
  };
}

/**
 * Extracts a crisp 1–2 character monogram for addons without a working logo image.
 */
export function addonMonogram(name: string): string {
  const cleaned = name
    .replace(/^https?:\/\//i, '')
    .replace(/[^\p{L}\p{N}\s-]+/gu, ' ')
    .trim();
  if (!cleaned) return 'ST';

  const camelSplit = cleaned.replace(/([a-z])([A-Z])/g, '$1 $2');
  const words = camelSplit.split(/[\s.-]+/).filter(Boolean);
  if (words.length >= 2) {
    return `${words[0][0] ?? ''}${words[1][0] ?? ''}`.toUpperCase();
  }
  return cleaned.slice(0, 2).toUpperCase();
}

function titleCaseToken(token: string): string {
  return token
    .split(/[_-]+/)
    .filter(Boolean)
    .map((part) => part.charAt(0).toUpperCase() + part.slice(1))
    .join(' ');
}
