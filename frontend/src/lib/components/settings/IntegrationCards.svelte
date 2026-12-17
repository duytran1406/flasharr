<script lang="ts">
  import { resolve } from '$app/paths';
  import { Badge, Button, type BadgeVariant } from '@media-set/core-ui';
  import type { HealthCheckDto } from '$lib/api/generated/HealthCheckDto';
  import type { PluginDto } from '$lib/api/generated/PluginDto';
  import type { PluginInstanceDto } from '$lib/api/generated/PluginInstanceDto';
  import type { ProviderStatusDto } from '$lib/api/generated/ProviderStatusDto';
  import StremioAddonsSettings from '$lib/components/settings/StremioAddonsSettings.svelte';
  import type { LibraryOverview } from '$lib/stores/arr';

  export interface RecentHealthCheck {
    check: HealthCheckDto;
    checkedAt: number;
  }

  export interface CatalogPluginMeta {
    slug: string;
    fallbackName: string;
    icon: string;
    logo?: string;
    capabilityLabel: string;
    summary: string;
    defaultEndpoint?: string;
    zeroKey?: boolean;
    optionalBridge?: boolean;
    envFallbackVar?: string;
    addLabel: string;
  }

  interface Props {
    plugins: PluginDto[];
    instances: PluginInstanceDto[];
    statuses: Record<string, ProviderStatusDto>;
    recentChecks: Record<string, RecentHealthCheck>;
    unsavedChecks: Record<string, HealthCheckDto>;
    libraryOverview?: LibraryOverview | null;
    loading?: boolean;
    refreshing?: boolean;
    loadError?: string;
    testingInstanceIds?: Record<string, boolean>;
    testingPluginSlugs?: Record<string, boolean>;
    enablingSlugs?: Record<string, boolean>;
    enablingAllPublic?: boolean;
    togglingIds?: Record<string, boolean>;
    onRefresh: () => void;
    onQuickEnable: (slug: string) => void;
    onQuickEnableAllPublic: () => void;
    onOpenAdd: (slug: string) => void;
    onOpenEdit: (instance: PluginInstanceDto) => void;
    onTestInstance: (instance: PluginInstanceDto) => void;
    onTestZeroConfig: (slug: string) => void;
    onToggleEnabled: (instance: PluginInstanceDto) => void;
    onRequestDelete: (instance: PluginInstanceDto) => void;
  }

  function formatLibrarySize(bytes: number): string {
    const mb = bytes / 1048576;
    if (mb < 1024) return `${mb.toFixed(1)} MB`;
    const gb = mb / 1024;
    return gb < 1024 ? `${gb.toFixed(1)} GB` : `${(gb / 1024).toFixed(1)} TB`;
  }

  const PUBLIC_TRACKERS: readonly CatalogPluginMeta[] = [
    {
      slug: 'nyaa',
      fallbackName: 'Nyaa',
      icon: 'animation',
      capabilityLabel: 'Anime · RSS · >=1.5s Pacing',
      summary:
        'Zero-key public anime tracker and live RSS feed with category and trusted-uploader filters.',
      defaultEndpoint: 'https://nyaa.si',
      zeroKey: true,
      addLabel: 'Add Mirror',
    },
    {
      slug: 'subsplease',
      fallbackName: 'SubsPlease',
      icon: 'subtitles',
      capabilityLabel: 'Simulcast · RSS · >=1.5s Pacing',
      summary:
        'Zero-key simulcast anime releases and recent-episode RSS polling (1080p default filter).',
      defaultEndpoint: 'https://subsplease.org',
      zeroKey: true,
      addLabel: 'Add Mirror',
    },
    {
      slug: 'yts',
      fallbackName: 'YTS',
      icon: 'movie',
      capabilityLabel: 'Movies · >=1.5s Pacing',
      summary: 'Zero-key compact 1080p and 2160p movie torrents matched by IMDb ID and title.',
      defaultEndpoint: 'https://yts.mx',
      zeroKey: true,
      addLabel: 'Add Mirror',
    },
    {
      slug: 'eztv',
      fallbackName: 'EZTV',
      icon: 'live_tv',
      capabilityLabel: 'TV Series · >=1.5s Pacing',
      summary: 'Zero-key TV episode and season-pack releases with polite rate pacing.',
      defaultEndpoint: 'https://eztvx.to',
      zeroKey: true,
      addLabel: 'Add Mirror',
    },
    {
      slug: 'x1337',
      fallbackName: '1337x',
      icon: 'public',
      capabilityLabel: 'Movies & TV · >=1.5s Pacing',
      summary:
        'Zero-key general movie, series, and season-pack torrent search with mirror support.',
      defaultEndpoint: 'https://1337x.to',
      zeroKey: true,
      addLabel: 'Add Mirror',
    },
  ];

  const TORZNAB_META: CatalogPluginMeta = {
    slug: 'torznab',
    fallbackName: 'Torznab / RSS Feed',
    icon: 'rss_feed',
    capabilityLabel: 'Torznab · Newznab · Plain RSS',
    summary:
      'Connect direct Torznab, Newznab, or plain RSS/Atom feeds with built-in circuit-breaker pacing.',
    addLabel: 'Add Feed',
  };

  const PROWLARR_META: CatalogPluginMeta = {
    slug: 'prowlarr',
    fallbackName: 'Prowlarr',
    icon: 'hub',
    logo: '/images/integrations/prowlarr.svg',
    capabilityLabel: 'Optional External Bridge',
    summary:
      'Optional external Prowlarr server bridge for private trackers that require cookie or proxy workflows.',
    optionalBridge: true,
    addLabel: 'Add Prowlarr Bridge',
  };

  const SUBTITLE_PROVIDERS: readonly CatalogPluginMeta[] = [
    {
      slug: 'opensubtitles',
      fallbackName: 'OpenSubtitles',
      icon: 'closed_caption',
      capabilityLabel: 'VI + EN · REST API v1',
      summary:
        'OpenSubtitles.com REST API v1 provider for Vietnamese and English .srt/.ass/.vtt sidecars.',
      defaultEndpoint: 'https://api.opensubtitles.com',
      addLabel: 'Configure OpenSubtitles',
    },
    {
      slug: 'subdl',
      fallbackName: 'Subdl',
      icon: 'translate',
      capabilityLabel: 'VI + EN · JSON + ZIP',
      summary:
        'Subdl v1 archive provider with strong Vietnamese and English movie and series coverage.',
      defaultEndpoint: 'https://api.subdl.com',
      addLabel: 'Configure Subdl',
    },
    {
      slug: 'podnapisi',
      fallbackName: 'Podnapisi',
      icon: 'verified',
      capabilityLabel: 'VI + EN · Zero API Key',
      summary:
        'Zero-key Podnapisi XML + ZIP provider. Active automatically as fallback; add an instance to customize mirror URL or track health.',
      defaultEndpoint: 'https://www.podnapisi.net',
      zeroKey: true,
      addLabel: 'Add Podnapisi Instance',
    },
  ];

  const MEDIA_SERVERS: readonly CatalogPluginMeta[] = [
    {
      slug: 'jellyfin',
      fallbackName: 'Jellyfin',
      icon: 'dns',
      capabilityLabel: 'Jellyfin 10.8-10.10+ · Path Map',
      summary:
        'Targeted incremental /Library/Media/Updated notifications via X-Emby-Token with container path_from → path_to translation.',
      addLabel: 'Add Jellyfin Server',
    },
    {
      slug: 'emby',
      fallbackName: 'Emby',
      icon: 'connected_tv',
      capabilityLabel: 'Emby 4.x · Path Map',
      summary:
        'Non-destructive Emby library update notifications on import and subtitle placement with container mount mapping.',
      addLabel: 'Add Emby Server',
    },
  ];

  const METADATA_AND_HOSTING: readonly CatalogPluginMeta[] = [
    {
      slug: 'tmdb',
      fallbackName: 'TMDB',
      icon: 'theaters',
      logo: '/images/integrations/tmdb.svg',
      capabilityLabel: 'Movies & Discovery · SQLite Cache',
      summary:
        'Movie details, posters, and discovery feeds backed by SQLite metadata cache (instance key or TMDB_API_KEY env fallback).',
      envFallbackVar: 'TMDB_API_KEY',
      addLabel: 'Configure TMDB',
    },
    {
      slug: 'tvdb',
      fallbackName: 'TVDB',
      icon: 'tv',
      logo: '/images/integrations/tvdb.png',
      capabilityLabel: 'Canonical Series · SQLite Cache',
      summary:
        'Canonical TV series, season, and episode air-date metadata (instance key or TVDB_API_KEY env fallback).',
      envFallbackVar: 'TVDB_API_KEY',
      addLabel: 'Configure TVDB',
    },
    {
      slug: 'http_host',
      fallbackName: 'Direct HTTP & Debrid Hosting',
      icon: 'cloud_download',
      capabilityLabel: '1..16-Segment DDL · Debrid Unrestrict',
      summary:
        'Zero-config direct HTTP/HTTPS range resolver is always active; add instances for /unrestrict/link debrid APIs or authenticated private HTTP hosts.',
      zeroKey: true,
      addLabel: 'Add Debrid / Private Host',
    },
  ];

  const DEDICATED_OR_CATEGORIZED_SLUGS = new Set<string>([
    'fshare',
    'torbox',
    'stremio',
    'discord',
    'telegram',
    'ntfy',
    'webhook',
    ...PUBLIC_TRACKERS.map((item) => item.slug),
    TORZNAB_META.slug,
    PROWLARR_META.slug,
    ...SUBTITLE_PROVIDERS.map((item) => item.slug),
    ...MEDIA_SERVERS.map((item) => item.slug),
    ...METADATA_AND_HOSTING.map((item) => item.slug),
  ]);

  let {
    plugins,
    instances,
    statuses,
    recentChecks,
    unsavedChecks,
    libraryOverview = null,
    loading = false,
    refreshing = false,
    loadError = '',
    testingInstanceIds = {},
    testingPluginSlugs = {},
    enablingSlugs = {},
    enablingAllPublic = false,
    togglingIds = {},
    onRefresh,
    onQuickEnable,
    onQuickEnableAllPublic,
    onOpenAdd,
    onOpenEdit,
    onTestInstance,
    onTestZeroConfig,
    onToggleEnabled,
    onRequestDelete,
  }: Props = $props();

  const pluginBySlug = $derived<Record<string, PluginDto>>(
    Object.fromEntries(plugins.map((plugin) => [plugin.plugin, plugin])),
  );

  const extraPlugins = $derived<CatalogPluginMeta[]>(
    plugins
      .filter((plugin) => !DEDICATED_OR_CATEGORIZED_SLUGS.has(plugin.plugin))
      .map((plugin) => ({
        slug: plugin.plugin,
        fallbackName: plugin.name,
        icon: 'extension',
        capabilityLabel: plugin.ports.length > 0 ? plugin.ports.join(' · ') : 'Plugin Extension',
        summary: `Registered ${plugin.name} integration (${plugin.fields.length} configurable field${plugin.fields.length === 1 ? '' : 's'}).`,
        zeroKey: plugin.fields.every((field) => !field.required),
        addLabel: `Add ${plugin.name}`,
      })),
  );

  const visibleInstances = $derived(
    instances.filter((item) => item.plugin !== 'fshare' && item.plugin !== 'torbox'),
  );

  const enabledInstanceCount = $derived(visibleInstances.filter((item) => item.enabled).length);

  const healthyInstanceCount = $derived(
    visibleInstances.filter((item) => {
      if (!item.enabled) return false;
      const check = effectiveCheck(item);
      return check?.healthy === true;
    }).length,
  );

  const missingPublicTrackersCount = $derived(
    PUBLIC_TRACKERS.filter(
      (meta) =>
        Boolean(pluginBySlug[meta.slug]) &&
        !instances.some((instance) => instance.plugin === meta.slug),
    ).length,
  );

  function instancesFor(slug: string): PluginInstanceDto[] {
    return instances.filter((instance) => instance.plugin === slug);
  }

  function displayNameFor(meta: CatalogPluginMeta): string {
    return pluginBySlug[meta.slug]?.name ?? meta.fallbackName;
  }

  function isRegistered(slug: string): boolean {
    return Boolean(pluginBySlug[slug]);
  }

  function effectiveCheck(instance: PluginInstanceDto): HealthCheckDto | null {
    const serverStatus = statuses[instance.id];
    const recent = recentChecks[instance.id];
    if (recent && (!serverStatus?.checked_at || recent.checkedAt >= serverStatus.checked_at)) {
      return recent.check;
    }
    return serverStatus?.last_check ?? recent?.check ?? null;
  }

  function healthBadgeFor(instance: PluginInstanceDto): {
    variant: BadgeVariant;
    label: string;
  } {
    if (testingInstanceIds[instance.id]) {
      return { variant: 'info', label: 'TESTING…' };
    }
    if (!instance.enabled) {
      return { variant: 'grey', label: 'DISABLED' };
    }
    const check = effectiveCheck(instance);
    if (!check) {
      return { variant: 'primary', label: 'ACTIVE · UNTESTED' };
    }
    if (check.healthy) {
      const latency =
        check.latency_ms !== null && check.latency_ms > 0 ? ` · ${check.latency_ms}ms` : '';
      return { variant: 'success', label: `HEALTHY${latency}` };
    }
    return { variant: 'danger', label: 'UNHEALTHY' };
  }

  function readTextSetting(instance: PluginInstanceDto, key: string): string | null {
    const raw = instance.settings[key];
    if (typeof raw !== 'string') return null;
    const trimmed = raw.trim();
    return trimmed.length > 0 ? trimmed : null;
  }

  function readNumberSetting(instance: PluginInstanceDto, key: string): number | null {
    const raw = instance.settings[key];
    return typeof raw === 'number' && Number.isFinite(raw) ? raw : null;
  }

  function readBoolSetting(instance: PluginInstanceDto, key: string): boolean {
    return instance.settings[key] === true;
  }

  function hasSecretSet(instance: PluginInstanceDto, secretName: string): boolean {
    return instance.secrets.some((secret) => secret.name === secretName && secret.set);
  }

  function instanceChips(instance: PluginInstanceDto, meta: CatalogPluginMeta): string[] {
    const chips: string[] = [];
    const url =
      readTextSetting(instance, 'url') ??
      readTextSetting(instance, 'base_url') ??
      readTextSetting(instance, 'unrestrict_url');

    if (url) {
      chips.push(url);
    } else if (meta.defaultEndpoint) {
      chips.push(`${meta.defaultEndpoint} (default)`);
    } else if (meta.slug === 'http_host') {
      chips.push('Direct HTTP/HTTPS Range Resolver');
    }

    if (meta.slug === 'jellyfin' || meta.slug === 'emby') {
      const pathFrom = readTextSetting(instance, 'path_from');
      const pathTo = readTextSetting(instance, 'path_to');
      if (pathFrom && pathTo) {
        chips.push(`Path map: ${pathFrom} → ${pathTo}`);
      } else {
        chips.push('Path map: Direct host paths');
      }
    }

    if (meta.slug === 'torznab') {
      const format = (readTextSetting(instance, 'format') ?? 'torznab').toUpperCase();
      chips.push(`Format: ${format}`);
    }

    const category =
      readTextSetting(instance, 'category') ?? readTextSetting(instance, 'categories');
    if (category) {
      chips.push(`Cat: ${category}`);
    }

    const resolution = readTextSetting(instance, 'resolution');
    if (resolution) {
      chips.push(`Res: ${resolution}`);
    }

    if (readBoolSetting(instance, 'trusted_only')) {
      chips.push('Trusted only');
    }
    if (readBoolSetting(instance, 'no_remakes')) {
      chips.push('No remakes');
    }

    const allowedHosts = readTextSetting(instance, 'allowed_hosts');
    if (allowedHosts) {
      chips.push(`Hosts: ${allowedHosts}`);
    }

    const paceMs =
      readNumberSetting(instance, 'min_gap_ms') ?? readNumberSetting(instance, 'min_interval_ms');
    if (paceMs !== null) {
      chips.push(`Pace: ${paceMs}ms`);
    }

    if (hasSecretSet(instance, 'api_key')) {
      chips.push('API key: set');
    } else if (meta.envFallbackVar) {
      chips.push(`Key: ${meta.envFallbackVar} env`);
    }

    if (hasSecretSet(instance, 'bearer_token')) {
      chips.push('Bearer token: set');
    }
    if (hasSecretSet(instance, 'custom_headers')) {
      chips.push('Custom headers: set');
    }

    return chips;
  }
</script>

{#snippet instanceRow(instance: PluginInstanceDto, meta: CatalogPluginMeta)}
  {@const badge = healthBadgeFor(instance)}
  {@const check = effectiveCheck(instance)}
  {@const chips = instanceChips(instance, meta)}
  <div
    class="instance-row"
    class:disabled={!instance.enabled}
    class:unhealthy={check?.healthy === false && instance.enabled}
  >
    <div class="instance-top">
      <div class="instance-identity">
        <strong class="instance-name">{instance.name}</strong>
        <Badge variant={badge.variant} text={badge.label} size="xs" noDot={false} />
      </div>
      <div class="instance-actions">
        <Button
          variant="secondary"
          size="sm"
          icon="network_check"
          loading={Boolean(testingInstanceIds[instance.id])}
          disabled={Boolean(togglingIds[instance.id])}
          onclick={() => onTestInstance(instance)}
        >
          Test
        </Button>
        <Button
          variant="ghost"
          size="sm"
          icon="tune"
          disabled={!isRegistered(instance.plugin)}
          onclick={() => onOpenEdit(instance)}
        >
          Configure
        </Button>
        <Button
          variant="ghost"
          size="sm"
          icon={instance.enabled ? 'pause_circle' : 'play_circle'}
          loading={Boolean(togglingIds[instance.id])}
          onclick={() => onToggleEnabled(instance)}
        >
          {instance.enabled ? 'Disable' : 'Enable'}
        </Button>
        <Button
          variant="danger"
          size="sm"
          icon="delete_outline"
          onclick={() => onRequestDelete(instance)}
        >
          Delete
        </Button>
      </div>
    </div>

    {#if chips.length > 0}
      <div class="chip-list" aria-label={`${instance.name} configuration summary`}>
        {#each chips as chip (chip)}
          <span class="meta-chip">{chip}</span>
        {/each}
      </div>
    {/if}

    {#if check?.message}
      <p class="health-message" class:error={!check.healthy} role="status">
        <span class="material-icons" aria-hidden="true">
          {check.healthy ? 'check_circle' : 'error_outline'}
        </span>
        <span>{check.message}</span>
      </p>
    {/if}
  </div>
{/snippet}

{#snippet pluginCard(meta: CatalogPluginMeta)}
  {@const configured = instancesFor(meta.slug)}
  {@const registered = isRegistered(meta.slug)}
  {@const unsavedProbe = unsavedChecks[meta.slug]}
  <article class="plugin-card" class:configured={configured.length > 0}>
    <div class="card-halftone" aria-hidden="true"></div>

    <header class="plugin-card-head">
      <div class="plugin-title-group">
        <span class="plugin-icon-box" aria-hidden="true">
          {#if meta.logo}
            <img src={meta.logo} alt="" class="plugin-logo" />
          {:else}
            <span class="material-icons">{meta.icon}</span>
          {/if}
        </span>
        <div class="plugin-heading-text">
          <div class="plugin-title-row">
            <h4>{displayNameFor(meta)}</h4>
            {#if meta.zeroKey}
              <Badge variant="success" text="ZERO-KEY" size="xs" />
            {/if}
            {#if meta.optionalBridge}
              <Badge variant="warning" text="OPTIONAL BRIDGE" size="xs" />
            {/if}
            {#if configured.length > 0}
              <Badge
                variant="primary"
                text={`${configured.length} ${configured.length === 1 ? 'INSTANCE' : 'INSTANCES'}`}
                size="xs"
              />
            {/if}
          </div>
          <span class="capability-tag">{meta.capabilityLabel}</span>
        </div>
      </div>
    </header>

    <p class="plugin-summary">{meta.summary}</p>

    {#if configured.length > 0}
      <div class="instance-list">
        {#each configured as instance (instance.id)}
          {@render instanceRow(instance, meta)}
        {/each}
      </div>
    {/if}

    {#if configured.length === 0 && unsavedProbe}
      <p class="health-message" class:error={!unsavedProbe.healthy} role="status">
        <span class="material-icons" aria-hidden="true">
          {unsavedProbe.healthy ? 'check_circle' : 'error_outline'}
        </span>
        <span>
          {unsavedProbe.healthy ? 'Default endpoint reachable' : 'Probe failed'}: {unsavedProbe.message}
        </span>
      </p>
    {/if}

    <footer class="plugin-card-footer">
      {#if configured.length === 0}
        {#if meta.zeroKey}
          <Button
            variant="primary"
            size="sm"
            icon="bolt"
            loading={Boolean(enablingSlugs[meta.slug])}
            disabled={!registered || enablingAllPublic}
            onclick={() => onQuickEnable(meta.slug)}
          >
            Quick Enable Default
          </Button>
          <Button
            variant="secondary"
            size="sm"
            icon="network_check"
            loading={Boolean(testingPluginSlugs[meta.slug])}
            disabled={!registered}
            onclick={() => onTestZeroConfig(meta.slug)}
          >
            Test Default
          </Button>
          <Button
            variant="ghost"
            size="sm"
            icon="tune"
            disabled={!registered}
            onclick={() => onOpenAdd(meta.slug)}
          >
            Customize
          </Button>
        {:else}
          <Button
            variant="primary"
            size="sm"
            icon="add"
            disabled={!registered}
            onclick={() => onOpenAdd(meta.slug)}
          >
            {meta.addLabel}
          </Button>
        {/if}
      {:else}
        <Button
          variant="ghost"
          size="sm"
          icon="add"
          disabled={!registered}
          onclick={() => onOpenAdd(meta.slug)}
        >
          {meta.addLabel}
        </Button>
      {/if}
    </footer>
  </article>
{/snippet}

<div class="integrations-workspace" aria-label="Integrations">
  <!-- Compact Native Embedded Radarr-lite & Sonarr-lite Status Banner -->
  <section class="embedded-arr-banner" aria-labelledby="embedded-arr-heading">
    <div class="banner-halftone" aria-hidden="true"></div>
    <div class="embedded-banner-main">
      <div class="embedded-banner-copy">
        <div class="embedded-title-row">
          <span class="embedded-icon" aria-hidden="true">
            <span class="material-icons">memory</span>
          </span>
          <h2 id="embedded-arr-heading">Embedded Radarr-lite &amp; Sonarr-lite</h2>
          <Badge variant="success" text="IN-PROCESS NATIVE" size="sm" noDot={false} />
        </div>
        <p class="embedded-description">
          Movie and TV library automation, quality profiles, root folders, RSS monitoring, and
          atomic hardlink imports run natively inside Flasharr. No external Sonarr/Radarr containers
          or Newznab/SABnzbd loopback adapters required.
        </p>
      </div>

      <div class="embedded-banner-controls">
        <Button variant="primary" size="sm" icon="tune" href={resolve('/arr/settings')}>
          Profiles &amp; Root Folders
        </Button>
        <Button
          variant="ghost"
          size="sm"
          icon="refresh"
          loading={refreshing}
          disabled={loading}
          onclick={onRefresh}
        >
          Refresh Health
        </Button>
      </div>
    </div>

    <div class="embedded-telemetry-strip" aria-label="Embedded library and plugin telemetry">
      <div class="telemetry-pill">
        <small>ACTIVE PLUGINS</small>
        <b>{enabledInstanceCount}</b>
      </div>
      <div class="telemetry-pill">
        <small>HEALTHY</small>
        <b class="accent-mint">{healthyInstanceCount}</b>
      </div>
      {#if libraryOverview}
        <div class="telemetry-pill">
          <small>MOVIES</small>
          <b>{libraryOverview.movies_with_files}/{libraryOverview.movie_count}</b>
        </div>
        <div class="telemetry-pill">
          <small>SERIES</small>
          <b>{libraryOverview.series_count}</b>
        </div>
        <div class="telemetry-pill">
          <small>EPISODES</small>
          <b>{libraryOverview.episodes_with_files}/{libraryOverview.total_episodes}</b>
        </div>
        <div class="telemetry-pill">
          <small>LIBRARY DISK</small>
          <b>{formatLibrarySize(libraryOverview.total_size_on_disk)}</b>
        </div>
      {/if}
    </div>
  </section>

  {#if loadError}
    <div class="error-callout" role="alert">
      <span class="material-icons" aria-hidden="true">error_outline</span>
      <div class="error-callout-copy">
        <strong>Plugin registry could not be loaded</strong>
        <p>{loadError} Verify the server plugins capability is active and retry.</p>
      </div>
      <Button variant="secondary" size="sm" icon="refresh" onclick={onRefresh}>Retry</Button>
    </div>
  {/if}

  {#if loading && plugins.length === 0}
    <div class="skeleton-grid" aria-live="polite" aria-busy="true">
      {#each ['s1', 's2', 's3', 's4'] as key (key)}
        <div class="skeleton-card">
          <div class="skeleton-bar title"></div>
          <div class="skeleton-bar body"></div>
          <div class="skeleton-bar actions"></div>
        </div>
      {/each}
    </div>
  {:else}
    <!-- 1) Built-in Public Trackers (Zero-Prowlarr) -->
    <section class="category-section" aria-labelledby="section-public-trackers">
      <header class="section-header">
        <div class="section-heading-block">
          <div class="section-title-row">
            <h3 id="section-public-trackers">Built-in Public Trackers (Zero-Prowlarr)</h3>
            <Badge variant="primary" text="5 BUILT-IN" size="xs" />
          </div>
          <p>
            Direct anime, movie, and TV torrent search with automatic &gt;=1500 ms polite request
            pacing and SSRF-guarded mirror customization. Zero external indexer setup required.
          </p>
        </div>

        <div class="section-header-actions">
          {#if missingPublicTrackersCount > 0}
            <Button
              variant="flash"
              size="sm"
              icon="bolt"
              loading={enablingAllPublic}
              onclick={onQuickEnableAllPublic}
            >
              Quick Enable All Defaults ({missingPublicTrackersCount})
            </Button>
          {:else}
            <Badge variant="success" text="ALL 5 TRACKERS CONFIGURED" size="sm" noDot={false} />
          {/if}
        </div>
      </header>

      <div class="cards-grid cards-grid--trackers">
        {#each PUBLIC_TRACKERS as meta (meta.slug)}
          {@render pluginCard(meta)}
        {/each}
      </div>
    </section>

    <!-- 2) Torznab / RSS Feeds, Stremio & Optional Prowlarr Bridge -->
    <section class="category-section" aria-labelledby="section-torznab-stremio">
      <header class="section-header">
        <div class="section-heading-block">
          <div class="section-title-row">
            <h3 id="section-torznab-stremio">
              Torznab / RSS Feeds, Stremio &amp; Optional Prowlarr Bridge
            </h3>
            <Badge variant="info" text="SYNDICATION &amp; STREAMS" size="xs" />
          </div>
          <p>
            Add direct Torznab, Newznab, or plain RSS/Atom feeds alongside Stremio manifest addons,
            or attach an optional Prowlarr bridge for private-tracker proxies.
          </p>
        </div>
      </header>

      <div class="syndication-layout">
        <div class="syndication-stack">
          {@render pluginCard(TORZNAB_META)}
          {@render pluginCard(PROWLARR_META)}
        </div>
        <div class="stremio-host">
          <StremioAddonsSettings />
        </div>
      </div>
    </section>

    <!-- 3) Bazarr-Lite Subtitle Providers (VI + EN) -->
    <section class="category-section" aria-labelledby="section-subtitles">
      <header class="section-header">
        <div class="section-heading-block">
          <div class="section-title-row">
            <h3 id="section-subtitles">Bazarr-Lite Subtitle Providers (VI + EN)</h3>
            <Badge variant="purple" text="VI + EN PRIMARY" size="xs" />
          </div>
          <p>
            Automated Vietnamese and English subtitle search, archive extraction, and sidecar
            placement aligned to imported media files.
          </p>
        </div>
      </header>

      <div class="auto-pipeline-note" role="note">
        <span class="material-icons" aria-hidden="true">auto_awesome</span>
        <p>
          <strong>Automatic In-Process Baseline:</strong> Pure-Rust MKV/MP4 embedded subtitle track
          probing and zero-key <strong>Podnapisi</strong> fallback are active automatically. Add OpenSubtitles
          or Subdl API keys below to expand Vietnamese and English release coverage.
        </p>
      </div>

      <div class="cards-grid cards-grid--three">
        {#each SUBTITLE_PROVIDERS as meta (meta.slug)}
          {@render pluginCard(meta)}
        {/each}
      </div>
    </section>

    <!-- 4) Downstream Media Servers (Jellyfin / Emby) -->
    <section class="category-section" aria-labelledby="section-media-servers">
      <header class="section-header">
        <div class="section-heading-block">
          <div class="section-title-row">
            <h3 id="section-media-servers">Downstream Media Servers (Jellyfin / Emby)</h3>
            <Badge variant="success" text="TARGETED REFRESH" size="xs" />
          </div>
          <p>
            Trigger instant, non-destructive library updates after imports and subtitle downloads,
            with container mount <code>path_from → path_to</code> translation.
          </p>
        </div>
      </header>

      <div class="cards-grid cards-grid--two">
        {#each MEDIA_SERVERS as meta (meta.slug)}
          {@render pluginCard(meta)}
        {/each}
      </div>
    </section>

    <!-- 5) Metadata & Direct HTTP/Debrid Hosting -->
    <section class="category-section" aria-labelledby="section-metadata-hosting">
      <header class="section-header">
        <div class="section-heading-block">
          <div class="section-title-row">
            <h3 id="section-metadata-hosting">Metadata &amp; Direct HTTP/Debrid Hosting</h3>
            <Badge variant="default" text="ENRICHMENT &amp; DDL" size="xs" />
          </div>
          <p>
            Configure TMDB and TVDB metadata keys alongside optional generic debrid
            <code>/unrestrict/link</code> endpoints and authenticated private HTTP hosts.
          </p>
        </div>
      </header>

      <div class="cards-grid cards-grid--three">
        {#each METADATA_AND_HOSTING as meta (meta.slug)}
          {@render pluginCard(meta)}
        {/each}
      </div>
    </section>

    {#if extraPlugins.length > 0}
      <section class="category-section" aria-labelledby="section-extra-plugins">
        <header class="section-header">
          <div class="section-heading-block">
            <div class="section-title-row">
              <h3 id="section-extra-plugins">Additional Registered Plugins</h3>
              <Badge variant="count" text={`${extraPlugins.length}`} size="xs" />
            </div>
            <p>Runtime plugin descriptors discovered dynamically from the server registry.</p>
          </div>
        </header>

        <div class="cards-grid cards-grid--three">
          {#each extraPlugins as meta (meta.slug)}
            {@render pluginCard(meta)}
          {/each}
        </div>
      </section>
    {/if}
  {/if}
</div>

<style>
  .integrations-workspace {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-xl);
    width: 100%;
    height: 100%;
    min-height: 0;
    align-self: stretch;
    overflow-y: auto;
    padding: var(--cui-space-xs) var(--cui-space-sm) var(--cui-space-xxl);
  }

  /* ── Top Native Embedded Radarr-lite & Sonarr-lite Banner ── */
  .embedded-arr-banner {
    position: relative;
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-md);
    padding: var(--cui-space-lg);
    border: 1px solid color-mix(in srgb, var(--cui-primary) 32%, var(--cui-glass-border));
    border-radius: var(--cui-radius-lg);
    background: linear-gradient(
      145deg,
      color-mix(in srgb, var(--cui-primary) 7%, var(--cui-surface-2)) 0%,
      var(--cui-glass-heavy) 65%
    );
    box-shadow: var(--cui-shadow-glass);
    overflow: hidden;
    flex-shrink: 0;
  }

  .banner-halftone,
  .card-halftone {
    position: absolute;
    inset: 0;
    background-image: radial-gradient(circle, var(--cui-primary) 1px, transparent 1px);
    background-size: 8px 8px;
    opacity: 0.03;
    pointer-events: none;
    mask-image: linear-gradient(to left, var(--cui-surface-0) 0%, transparent 70%);
    -webkit-mask-image: linear-gradient(to left, var(--cui-surface-0) 0%, transparent 70%);
  }

  .embedded-banner-main {
    position: relative;
    z-index: var(--cui-z-base);
    display: flex;
    flex-wrap: wrap;
    align-items: flex-start;
    justify-content: space-between;
    gap: var(--cui-space-md);
  }

  .embedded-banner-copy {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-xs);
    max-width: 68ch;
  }

  .embedded-title-row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--cui-space-sm);
  }

  .embedded-icon {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 36px;
    height: 36px;
    border: 1px solid color-mix(in srgb, var(--cui-primary) 38%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-primary) 12%, var(--cui-surface-1));
    color: var(--cui-primary);
  }

  .embedded-icon .material-icons {
    font-size: 1.2rem;
  }

  .embedded-title-row h2 {
    margin: 0;
    font-family: var(--cui-font-heading);
    font-size: var(--cui-text-xl);
    font-weight: 800;
    color: var(--cui-text-primary);
    letter-spacing: -0.02em;
  }

  .embedded-description {
    margin: 0;
    color: var(--cui-text-secondary);
    font-size: var(--cui-text-sm);
    line-height: 1.5;
  }

  .embedded-banner-controls {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--cui-space-xs);
  }

  .embedded-telemetry-strip {
    position: relative;
    z-index: var(--cui-z-base);
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(128px, 1fr));
    gap: var(--cui-space-xs);
  }

  .telemetry-pill {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-xxs);
    padding: var(--cui-space-xs) var(--cui-space-sm);
    border: 1px solid var(--cui-glass-border);
    background: color-mix(in srgb, var(--cui-surface-0) 75%, transparent);
  }

  .telemetry-pill small {
    color: var(--cui-text-tertiary);
    font: 700 0.65rem/1.1 var(--cui-font-mono);
    letter-spacing: 0.1em;
  }

  .telemetry-pill b {
    color: var(--cui-text-primary);
    font: 800 0.95rem/1.15 var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
  }

  .telemetry-pill b.accent-mint {
    color: var(--cui-secondary);
  }

  /* ── Error & Skeleton States ── */
  .error-callout {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--cui-space-sm);
    padding: var(--cui-space-md);
    border: 1px solid color-mix(in srgb, var(--cui-danger) 45%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-danger) 10%, var(--cui-surface-1));
    color: var(--cui-danger);
  }

  .error-callout-copy {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: var(--cui-space-xxs);
    min-width: 220px;
  }

  .error-callout-copy strong {
    font-size: var(--cui-text-sm);
    color: var(--cui-text-primary);
  }

  .error-callout-copy p {
    margin: 0;
    font-size: var(--cui-text-xs);
    color: var(--cui-danger);
  }

  .skeleton-grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(280px, 1fr));
    gap: var(--cui-space-md);
  }

  .skeleton-card {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-sm);
    padding: var(--cui-space-lg);
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-glass);
  }

  .skeleton-bar {
    background: var(--cui-surface-hover);
  }

  .skeleton-bar.title {
    width: 55%;
    height: 20px;
  }

  .skeleton-bar.body {
    width: 90%;
    height: 40px;
  }

  .skeleton-bar.actions {
    width: 45%;
    height: 36px;
    margin-top: var(--cui-space-xs);
  }

  /* ── Category Sections ── */
  .category-section {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-md);
    flex-shrink: 0;
  }

  .section-header {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-end;
    justify-content: space-between;
    gap: var(--cui-space-md);
    padding-bottom: var(--cui-space-sm);
    border-bottom: 1px solid var(--cui-glass-border);
  }

  .section-heading-block {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-xxs);
    max-width: 72ch;
  }

  .section-title-row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--cui-space-sm);
  }

  .section-title-row h3 {
    margin: 0;
    font-family: var(--cui-font-heading);
    font-size: var(--cui-text-lg);
    font-weight: 700;
    color: var(--cui-text-primary);
    letter-spacing: -0.02em;
  }

  .section-heading-block p {
    margin: 0;
    color: var(--cui-text-secondary);
    font-size: var(--cui-text-sm);
    line-height: 1.45;
  }

  .section-heading-block code {
    padding: 1px 5px;
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-surface-2);
    color: var(--cui-primary);
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
  }

  .section-header-actions {
    display: flex;
    align-items: center;
    gap: var(--cui-space-xs);
  }

  .auto-pipeline-note {
    display: flex;
    align-items: flex-start;
    gap: var(--cui-space-sm);
    padding: var(--cui-space-sm) var(--cui-space-md);
    border: 1px solid color-mix(in srgb, var(--cui-secondary) 28%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-secondary) 6%, var(--cui-surface-1));
  }

  .auto-pipeline-note .material-icons {
    color: var(--cui-secondary);
    font-size: 1.15rem;
    margin-top: 1px;
  }

  .auto-pipeline-note p {
    margin: 0;
    color: var(--cui-text-secondary);
    font-size: var(--cui-text-sm);
    line-height: 1.45;
  }

  .auto-pipeline-note strong {
    color: var(--cui-text-primary);
  }

  /* ── Grids ── */
  .cards-grid {
    display: grid;
    gap: var(--cui-space-md);
  }

  .cards-grid--trackers {
    grid-template-columns: repeat(auto-fit, minmax(290px, 1fr));
  }

  .cards-grid--three {
    grid-template-columns: repeat(auto-fit, minmax(310px, 1fr));
  }

  .cards-grid--two {
    grid-template-columns: repeat(auto-fit, minmax(360px, 1fr));
  }

  .syndication-layout {
    display: grid;
    grid-template-columns: minmax(0, 1.1fr) minmax(0, 0.9fr);
    gap: var(--cui-space-md);
    align-items: start;
  }

  .syndication-stack {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-md);
    min-width: 0;
  }

  .stremio-host {
    min-width: 0;
    min-height: 360px;
  }

  .stremio-host :global(.stremio-surface) {
    height: auto;
    max-height: 580px;
    border-radius: var(--cui-radius-lg);
    background: var(--cui-glass);
  }

  /* ── Individual Plugin Cards ── */
  .plugin-card {
    position: relative;
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-sm);
    padding: var(--cui-space-md) var(--cui-space-lg);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-lg);
    background: var(--cui-glass);
    backdrop-filter: blur(12px);
    overflow: hidden;
    transition:
      border-color var(--cui-duration-fast) var(--cui-ease-standard),
      box-shadow var(--cui-duration-fast) var(--cui-ease-standard);
  }

  .plugin-card:hover {
    border-color: color-mix(in srgb, var(--cui-primary) 30%, var(--cui-glass-border));
  }

  .plugin-card.configured {
    border-color: color-mix(in srgb, var(--cui-primary) 26%, var(--cui-glass-border));
    background: linear-gradient(
      160deg,
      color-mix(in srgb, var(--cui-primary) 4%, var(--cui-surface-2)) 0%,
      var(--cui-glass) 70%
    );
  }

  .plugin-card-head,
  .plugin-summary,
  .instance-list,
  .plugin-card-footer {
    position: relative;
    z-index: var(--cui-z-base);
  }

  .plugin-title-group {
    display: flex;
    align-items: flex-start;
    gap: var(--cui-space-sm);
  }

  .plugin-icon-box {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 38px;
    height: 38px;
    flex-shrink: 0;
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-surface-1);
    color: var(--cui-primary);
  }

  .plugin-icon-box .material-icons {
    font-size: 1.2rem;
  }

  .plugin-logo {
    width: 22px;
    height: 22px;
    object-fit: contain;
  }

  .plugin-heading-text {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 3px;
    min-width: 0;
  }

  .plugin-title-row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--cui-space-xs);
  }

  .plugin-title-row h4 {
    margin: 0;
    font-family: var(--cui-font-heading);
    font-size: var(--cui-text-base);
    font-weight: 700;
    color: var(--cui-text-primary);
  }

  .capability-tag {
    color: var(--cui-text-tertiary);
    font: 700 0.66rem/1.2 var(--cui-font-mono);
    letter-spacing: 0.08em;
    text-transform: uppercase;
  }

  .plugin-summary {
    margin: 0;
    color: var(--cui-text-secondary);
    font-size: var(--cui-text-xs);
    line-height: 1.5;
  }

  /* ── Configured Instance Rows ── */
  .instance-list {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-xs);
  }

  .instance-row {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-xs);
    padding: var(--cui-space-sm);
    border: 1px solid var(--cui-glass-border);
    background: color-mix(in srgb, var(--cui-surface-0) 72%, transparent);
  }

  .instance-row.disabled {
    opacity: 0.72;
  }

  .instance-row.unhealthy {
    border-color: color-mix(in srgb, var(--cui-danger) 40%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-danger) 6%, var(--cui-surface-0));
  }

  .instance-top {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--cui-space-xs);
  }

  .instance-identity {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--cui-space-xs);
    min-width: 0;
  }

  .instance-name {
    color: var(--cui-text-primary);
    font-size: var(--cui-text-sm);
    font-weight: 600;
  }

  .instance-actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--cui-space-xxs);
  }

  .chip-list {
    display: flex;
    flex-wrap: wrap;
    gap: var(--cui-space-xxs);
  }

  .meta-chip {
    display: inline-flex;
    align-items: center;
    max-width: 100%;
    padding: 3px 7px;
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-surface-1);
    color: var(--cui-text-secondary);
    font: 600 0.68rem/1.25 var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .health-message {
    position: relative;
    z-index: var(--cui-z-base);
    display: flex;
    align-items: flex-start;
    gap: var(--cui-space-xxs);
    margin: 0;
    color: var(--cui-secondary);
    font-size: var(--cui-text-xs);
    line-height: 1.4;
  }

  .health-message .material-icons {
    font-size: 0.95rem;
    margin-top: 1px;
    flex-shrink: 0;
  }

  .health-message.error {
    color: var(--cui-danger);
  }

  .plugin-card-footer {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--cui-space-xs);
    margin-top: auto;
    padding-top: var(--cui-space-xs);
  }

  @media (max-width: 1120px) {
    .syndication-layout {
      grid-template-columns: 1fr;
    }
  }

  @media (max-width: 900px) {
    .integrations-workspace {
      height: auto;
      overflow: visible;
      padding: 0 0 var(--cui-space-xl);
    }
  }

  @media (max-width: 640px) {
    .cards-grid--trackers,
    .cards-grid--three,
    .cards-grid--two {
      grid-template-columns: 1fr;
    }

    .embedded-arr-banner,
    .plugin-card {
      padding: var(--cui-space-md);
    }
  }
</style>
