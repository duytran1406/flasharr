import { describe, expect, it } from 'vitest';
import type { PluginInstanceDto } from '$lib/api/generated/PluginInstanceDto';
import type { StremioManifestPreviewDto } from '$lib/api/generated/StremioManifestPreviewDto';
import {
  STREMIO_PRESETS,
  addonMonogram,
  formatIdPrefixPills,
  formatMediaTypePills,
  formatResourcePills,
  getDebridConfigStatus,
  hasCustomConfigInInstallUrl,
  instanceToStremioAddon,
  isStremioPresetInstalled,
  isValidStremioInstallUrl,
  normalizeStremioInstallUrl,
  parseStringListSetting,
  previewToSettingsPayload,
  reorderAddonList,
  safeTransportHost,
  sortStremioAddons,
} from './stremioAddonHelpers';

describe('stremioAddonHelpers', () => {
  describe('normalizeStremioInstallUrl & validation', () => {
    it('normalizes stremio:// and STREMIO:// URLs to https://.../manifest.json', () => {
      expect(
        normalizeStremioInstallUrl(
          'stremio://torrentio.strem.fun/torbox=abc123/manifest.json#frag',
        ),
      ).toBe('https://torrentio.strem.fun/torbox=abc123/manifest.json');

      expect(normalizeStremioInstallUrl('  STREMIO://comet.elfhosted.com/cfg-segment/  ')).toBe(
        'https://comet.elfhosted.com/cfg-segment/manifest.json',
      );
    });

    it('appends /manifest.json when omitted and preserves query parameters', () => {
      expect(normalizeStremioInstallUrl('https://mediafusion.elfhosted.com')).toBe(
        'https://mediafusion.elfhosted.com/manifest.json',
      );
      expect(normalizeStremioInstallUrl('https://addon.example.com/custom?debrid=tb#section')).toBe(
        'https://addon.example.com/custom/manifest.json?debrid=tb',
      );
    });

    it('rejects plain http://, credentials in authority, and malformed URLs', () => {
      expect(isValidStremioInstallUrl('http://torrentio.strem.fun/manifest.json')).toBe(false);
      expect(isValidStremioInstallUrl('https://user:pass@torrentio.strem.fun/manifest.json')).toBe(
        false,
      );
      expect(isValidStremioInstallUrl('javascript:alert(1)')).toBe(false);
      expect(isValidStremioInstallUrl('')).toBe(false);
    });
  });

  describe('secret-safe custom config & transport host helpers', () => {
    it('detects custom config path segments or query strings without exposing tokens', () => {
      expect(hasCustomConfigInInstallUrl('https://torrentio.strem.fun/manifest.json')).toBe(false);
      expect(
        hasCustomConfigInInstallUrl(
          'stremio://torrentio.strem.fun/torbox=SECRET_TOKEN/manifest.json',
        ),
      ).toBe(true);
      expect(hasCustomConfigInInstallUrl('https://addon.example.com/manifest.json?cfg=1')).toBe(
        true,
      );
    });

    it('extracts only safe host[:port] from full URLs or host strings', () => {
      expect(
        safeTransportHost('https://torrentio.strem.fun:8443/torbox=SECRET_TOKEN/manifest.json'),
      ).toBe('torrentio.strem.fun:8443');
      expect(safeTransportHost('Comet.ElfHosted.com')).toBe('comet.elfhosted.com');
    });
  });

  describe('instanceToStremioAddon & legacy migration detection', () => {
    it('flags pre-overhaul origin-named instances as legacy unsynced and cleans display fallback', () => {
      const legacyInstance: PluginInstanceDto = {
        id: 'inst-legacy-1',
        plugin: 'stremio',
        name: 'https://torrentio.strem.fun',
        enabled: true,
        settings: {
          manifest_id: 'https://torrentio.strem.fun',
          name: 'https://torrentio.strem.fun',
        },
        secrets: [{ name: 'install_url', set: true }],
        created_at: 1700000000000,
        updated_at: 1700000000000,
      };

      const view = instanceToStremioAddon(legacyInstance);
      expect(view.isLegacyUnsynced).toBe(true);
      expect(view.name).toBe('torrentio.strem.fun');
      expect(view.transportHost).toBe('torrentio.strem.fun');
      expect(view.configureUrl).toBe('https://torrentio.strem.fun/configure');
    });

    it('hydrates rich manifest metadata from synced PluginInstanceDto.settings', () => {
      const syncedInstance: PluginInstanceDto = {
        id: 'inst-rich-1',
        plugin: 'stremio',
        name: 'Torrentio',
        enabled: true,
        settings: {
          manifest_id: 'com.stremio.torrentio.addon',
          name: 'Torrentio',
          version: '0.0.15',
          description: 'Provides torrent streams from scraped torrent providers.',
          logo: 'https://torrentio.strem.fun/images/logo_v1.png',
          resources: '["catalog","stream","subtitles"]',
          types: '["movie","series","anime"]',
          id_prefixes: '["tt","kitsu:","tmdb:"]',
          catalog_count: 2,
          configurable: true,
          configuration_required: false,
          has_custom_config: true,
          transport_host: 'torrentio.strem.fun',
          configure_url: 'https://torrentio.strem.fun/configure',
          priority: 1,
        },
        secrets: [{ name: 'install_url', set: true }],
        created_at: 1700000000000,
        updated_at: 1700000005000,
      };

      const view = instanceToStremioAddon(syncedInstance);
      expect(view.isLegacyUnsynced).toBe(false);
      expect(view.name).toBe('Torrentio');
      expect(view.manifestId).toBe('com.stremio.torrentio.addon');
      expect(view.version).toBe('0.0.15');
      expect(view.logo).toBe('https://torrentio.strem.fun/images/logo_v1.png');
      expect(view.resources).toEqual(['catalog', 'stream', 'subtitles']);
      expect(view.types).toEqual(['movie', 'series', 'anime']);
      expect(view.idPrefixes).toEqual(['tt', 'kitsu:', 'tmdb:']);
      expect(view.catalogCount).toBe(2);
      expect(view.configurable).toBe(true);
      expect(view.hasCustomConfig).toBe(true);
      expect(view.priority).toBe(1);
    });

    it('strips non-https logo URLs from settings', () => {
      const inst: PluginInstanceDto = {
        id: 'inst-bad-logo',
        plugin: 'stremio',
        name: 'Sample',
        enabled: true,
        settings: {
          manifest_id: 'org.sample',
          name: 'Sample',
          version: '1.0.0',
          logo: 'http://insecure.example.com/logo.png',
          resources: ['stream'],
          types: ['movie'],
        },
        secrets: [{ name: 'install_url', set: true }],
        created_at: 1,
        updated_at: 1,
      };
      expect(instanceToStremioAddon(inst).logo).toBeNull();
    });
  });

  describe('capability pills, Debrid status, sorting & monograms', () => {
    it('formats resources, media types, and id prefixes cleanly', () => {
      expect(formatResourcePills(['stream', 'catalog', 'subtitles', 'meta'], 4)).toEqual([
        { key: 'stream', label: 'Stream', tone: 'primary' },
        { key: 'catalog', label: 'Catalogs (4)', tone: 'accent' },
        { key: 'subtitles', label: 'Subtitles', tone: 'secondary' },
        { key: 'meta', label: 'Meta', tone: 'neutral' },
      ]);

      expect(formatMediaTypePills(['movie', 'series', 'anime']).map((p) => p.label)).toEqual([
        'Movie',
        'Series',
        'Anime',
      ]);

      expect(
        formatIdPrefixPills(['tt', 'imdb', 'tmdb:', 'kitsu:', 'tvdb']).map((p) => p.label),
      ).toEqual(['IMDb tt', 'TMDB', 'Kitsu', 'TVDB']);
    });

    it('distinguishes Debrid-configured, configurationRequired, and base manifests', () => {
      expect(
        getDebridConfigStatus({
          configurable: true,
          configurationRequired: false,
          hasCustomConfig: true,
          transportHost: 'torrentio.strem.fun',
        }).kind,
      ).toBe('configured');

      const req = getDebridConfigStatus({
        configurable: true,
        configurationRequired: true,
        hasCustomConfig: false,
        transportHost: 'comet.elfhosted.com',
      });
      expect(req.kind).toBe('required');
      expect(req.advisory).toContain('Configure');
      expect(req.configureUrl).toBe('https://comet.elfhosted.com/configure');

      const base = getDebridConfigStatus({
        configurable: true,
        configurationRequired: false,
        hasCustomConfig: false,
        transportHost: 'torrentio.strem.fun',
      });
      expect(base.kind).toBe('base');
      expect(base.advisory).toContain('TorBox');
    });

    it('roundtrips previewToSettingsPayload and sorts addons by priority', () => {
      const preview: StremioManifestPreviewDto = {
        manifest_id: 'org.stremio.mediafusion',
        name: 'MediaFusion',
        version: '4.3.1',
        description: 'Universal Stremio Add-on',
        logo: 'https://mediafusion.elfhosted.com/static/logo.png',
        background: null,
        resources: ['stream', 'catalog'],
        types: ['movie', 'series'],
        id_prefixes: ['tt', 'tmdb:'],
        catalog_count: 6,
        configurable: true,
        configuration_required: false,
        has_custom_config: true,
        transport_host: 'mediafusion.elfhosted.com',
        configure_url: 'https://mediafusion.elfhosted.com/configure',
        latency_ms: 118,
      };
      const payload = previewToSettingsPayload(preview, 0);
      expect(parseStringListSetting(payload.resources)).toEqual(['stream', 'catalog']);
      expect(payload.priority).toBe(0);

      const a = { id: 'a', priority: 2 } as ReturnType<typeof instanceToStremioAddon>;
      const b = { id: 'b', priority: 0 } as ReturnType<typeof instanceToStremioAddon>;
      const c = { id: 'c', priority: null } as ReturnType<typeof instanceToStremioAddon>;
      expect(sortStremioAddons([a, c, b]).map((x) => x.id)).toEqual(['b', 'a', 'c']);
    });

    it('Sorts addons, detects installed presets, and swaps priority cleanly', () => {
      const a = {
        id: 'a',
        name: 'Torrentio',
        manifestId: 'com.stremio.torrentio.addon',
        priority: 2,
      } as ReturnType<typeof instanceToStremioAddon>;
      const b = { id: 'b', name: 'Comet', manifestId: 'comet', priority: 0 } as ReturnType<
        typeof instanceToStremioAddon
      >;
      expect(isStremioPresetInstalled(STREMIO_PRESETS[0], [a, b])).toBe(true);
      expect(isStremioPresetInstalled(STREMIO_PRESETS[3], [a, b])).toBe(false);
      const swapped = reorderAddonList([b, a], 'a', -1);
      expect(swapped?.reordered.map((x) => `${x.id}:${x.priority}`)).toEqual(['a:0', 'b:1']);
    });

    it('builds 2-letter monograms and ships all 5 curated presets', () => {
      expect(addonMonogram('MediaFusion')).toBe('MF');
      expect(addonMonogram('Torrentio')).toBe('TO');
      expect(addonMonogram('StremThru Torz')).toBe('ST');
      expect(STREMIO_PRESETS.map((p) => p.name)).toEqual([
        'Torrentio',
        'Comet',
        'MediaFusion',
        'StremThru',
        'Jackettio',
      ]);
    });
  });
});
