<script lang="ts">
  import {
    BadgeCheck,
    Captions,
    CircleAlert,
    CirclePause,
    CirclePlay,
    Cpu,
    KeyRound,
    Languages,
    Network,
    Plus,
    Puzzle,
    RefreshCw,
    Server,
    SlidersHorizontal,
    Trash2,
    Tv,
  } from 'lucide-svelte';
  import { get as getStoreValue } from 'svelte/store';
  import { resolve } from '$app/paths';
  import { Badge, Button, type BadgeVariant } from '@media-set/core-ui';
  import type { HealthCheckDto } from '$lib/api/generated/HealthCheckDto';
  import type { PluginDto } from '$lib/api/generated/PluginDto';
  import type { PluginInstanceDto } from '$lib/api/generated/PluginInstanceDto';
  import type { ProviderStatusDto } from '$lib/api/generated/ProviderStatusDto';
  import type { SettingsTabId } from '$lib/components/settings/settingsTabs';
  import type { LibraryOverview } from '$lib/stores/arr';
  import { pageHeader } from '$lib/stores/pageHeader.svelte';

  export interface RecentHealthCheck {
    check: HealthCheckDto;
    checkedAt: number;
  }

  export interface CatalogPluginMeta {
    slug: string;
    fallbackName: string;
    icon: typeof BadgeCheck;
    logo?: string;
    summary: string;
    zeroKey?: boolean;
    multiInstance?: boolean;
    actionLabel: string;
  }

  interface Props {
    apiKeySet?: boolean | null;
    plugins: PluginDto[];
    instances: PluginInstanceDto[];
    statuses: Record<string, ProviderStatusDto>;
    recentChecks: Record<string, RecentHealthCheck>;
    libraryOverview?: LibraryOverview | null;
    loading?: boolean;
    refreshing?: boolean;
    loadError?: string;
    testingInstanceIds?: Record<string, boolean>;
    togglingIds?: Record<string, boolean>;
    sectionFilter?: 'all' | 'media' | 'alerts' | 'subtitles' | 'extra';
    includeExtra?: boolean;
    onRefresh: () => void;
    onOpenAdd: (slug: string) => void;
    onOpenEdit: (instance: PluginInstanceDto) => void;
    onTestInstance: (instance: PluginInstanceDto) => void;
    onToggleEnabled: (instance: PluginInstanceDto) => void;
    onRequestDelete: (instance: PluginInstanceDto) => void;
  }

  function formatLibrarySize(bytes: number): string {
    const mb = bytes / 1048576;
    if (mb < 1024) return `${mb.toFixed(1)} MB`;
    const gb = mb / 1024;
    return gb < 1024 ? `${gb.toFixed(1)} GB` : `${(gb / 1024).toFixed(1)} TB`;
  }

  const DOWNLOAD_CLIENTS: readonly CatalogPluginMeta[] = [
    {
      slug: 'qbittorrent',
      fallbackName: 'qBittorrent',
      icon: Network,
      summary:
        'External BitTorrent daemon (TCP + uTP via libtorrent). When enabled, torrents route through qBittorrent with embedded engine fallback.',
      zeroKey: true,
      multiInstance: true,
      actionLabel: 'Add',
    },
  ];

  const MEDIA_SERVERS: readonly CatalogPluginMeta[] = [
    {
      slug: 'jellyfin',
      fallbackName: 'Jellyfin',
      icon: Server,
      summary: 'Automatic Jellyfin library scan right after movie or episode import.',
      multiInstance: true,
      actionLabel: 'Add',
    },
    {
      slug: 'emby',
      fallbackName: 'Emby',
      icon: Tv,
      summary: 'Automatic Emby library scan when new media lands on disk.',
      multiInstance: true,
      actionLabel: 'Add',
    },
  ];

  const SUBTITLE_PROVIDERS: readonly CatalogPluginMeta[] = [
    {
      slug: 'opensubtitles',
      fallbackName: 'OpenSubtitles',
      icon: Captions,
      summary: 'REST API v1 provider for Vietnamese (VI) & English (EN) subtitles.',
      actionLabel: 'Configure',
    },
    {
      slug: 'subdl',
      fallbackName: 'SubDL',
      icon: Languages,
      summary: 'Archive subtitle provider for Vietnamese & English releases.',
      actionLabel: 'Configure',
    },
    {
      slug: 'podnapisi',
      fallbackName: 'Podnapisi',
      icon: BadgeCheck,
      summary: 'Zero-key subtitle fallback for movies and TV episodes.',
      zeroKey: true,
      actionLabel: 'Configure',
    },
    {
      slug: 'bazarr',
      fallbackName: 'Bazarr',
      icon: Server,
      summary: 'Connect your Bazarr server to pull indexed sidecars and provider searches.',
      actionLabel: 'Configure',
    },
  ];

  // Indexers are managed through Prowlarr under Sources; keep legacy indexer/host slugs out of Integrations.
  const KNOWN_SLUGS = new Set<string>([
    'fshare',
    'torbox',
    'stremio',
    'prowlarr',
    'tmdb',
    'tvdb',
    'discord',
    'telegram',
    'ntfy',
    'webhook',
    'x1337',
    'nyaa',
    'yts',
    'eztv',
    'subsplease',
    'torznab',
    'rss',
    'http_host',
    ...DOWNLOAD_CLIENTS.map((item) => item.slug),
    ...MEDIA_SERVERS.map((item) => item.slug),
    ...SUBTITLE_PROVIDERS.map((item) => item.slug),
  ]);

  let {
    apiKeySet = null,
    plugins,
    instances,
    statuses,
    recentChecks,
    libraryOverview = null,
    loading = false,
    refreshing = false,
    loadError = '',
    testingInstanceIds = {},
    togglingIds = {},
    sectionFilter = 'all',
    includeExtra = false,
    onRefresh,
    onOpenAdd,
    onOpenEdit,
    onTestInstance,
    onToggleEnabled,
    onRequestDelete,
  }: Props = $props();

  const pluginBySlug = $derived<Record<string, PluginDto>>(
    Object.fromEntries(plugins.map((plugin) => [plugin.plugin, plugin])),
  );

  const extraPlugins = $derived<CatalogPluginMeta[]>(
    plugins
      .filter((plugin) => !KNOWN_SLUGS.has(plugin.plugin))
      .map((plugin) => ({
        slug: plugin.plugin,
        fallbackName: plugin.name,
        icon: Puzzle,
        summary: `${plugin.name} plugin integration.`,
        zeroKey: plugin.fields.every((field) => !field.required),
        multiInstance: true,
        actionLabel: 'Add',
      })),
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

  function cardStatusBadge(configured: PluginInstanceDto[]): {
    variant: BadgeVariant;
    label: string;
  } {
    const activeCount = configured.filter((item) => item.enabled).length;
    if (activeCount > 0) {
      return { variant: 'success', label: `Active (${activeCount})` };
    }
    return { variant: 'grey', label: 'Off' };
  }

  function jumpToSettingsTab(event: MouseEvent, targetTab: SettingsTabId) {
    if (
      event.defaultPrevented ||
      event.button !== 0 ||
      event.metaKey ||
      event.ctrlKey ||
      event.shiftKey ||
      event.altKey
    ) {
      return;
    }
    const currentHeader = getStoreValue(pageHeader);
    if (currentHeader?.kind === 'tabs' && currentHeader.tabs.some((tab) => tab.id === targetTab)) {
      event.preventDefault();
      currentHeader.onSelect(targetTab);
    }
  }
</script>

{#snippet instanceRow(instance: PluginInstanceDto)}
  {@const check = effectiveCheck(instance)}
  {@const isTesting = Boolean(testingInstanceIds[instance.id])}
  {@const isToggling = Boolean(togglingIds[instance.id])}
  <div
    class="instance-row"
    class:disabled={!instance.enabled}
    class:unhealthy={check?.healthy === false && instance.enabled}
  >
    <button
      type="button"
      class="instance-identity"
      disabled={!isRegistered(instance.plugin)}
      title={check?.message || `Configure ${instance.name}`}
      onclick={() => onOpenEdit(instance)}
    >
      <span
        class="health-dot"
        class:ok={instance.enabled && check?.healthy === true}
        class:err={instance.enabled && check?.healthy === false}
        class:idle={!instance.enabled || !check}
        aria-hidden="true"
      ></span>
      <span class="instance-name">{instance.name}</span>
    </button>

    <div class="instance-actions">
      <button
        type="button"
        class="icon-action"
        title="Test connection"
        aria-label={`Test ${instance.name}`}
        disabled={isTesting || isToggling}
        onclick={() => onTestInstance(instance)}
      >
        {#if isTesting}<RefreshCw size={16} aria-hidden="true" />{:else}<Network
            size={16}
            aria-hidden="true"
          />{/if}
      </button>
      <button
        type="button"
        class="icon-action"
        title={`Configure ${instance.name}`}
        aria-label={`Configure ${instance.name}`}
        disabled={!isRegistered(instance.plugin)}
        onclick={() => onOpenEdit(instance)}
      >
        <SlidersHorizontal size={16} aria-hidden="true" />
      </button>
      <button
        type="button"
        class="icon-action"
        title={instance.enabled ? 'Disable' : 'Enable'}
        aria-label={`${instance.enabled ? 'Disable' : 'Enable'} ${instance.name}`}
        disabled={isToggling}
        onclick={() => onToggleEnabled(instance)}
      >
        {#if instance.enabled}<CirclePause size={16} aria-hidden="true" />{:else}<CirclePlay
            size={16}
            aria-hidden="true"
          />{/if}
      </button>
      <button
        type="button"
        class="icon-action danger"
        title={`Delete ${instance.name}`}
        aria-label={`Delete ${instance.name}`}
        onclick={() => onRequestDelete(instance)}
      >
        <Trash2 size={16} aria-hidden="true" />
      </button>
    </div>
  </div>
{/snippet}

{#snippet pluginCard(meta: CatalogPluginMeta)}
  {@const configured = instancesFor(meta.slug)}
  {@const registered = isRegistered(meta.slug)}
  {@const badge = cardStatusBadge(configured)}
  {@const editSingle = configured.length === 1 && !meta.multiInstance ? configured[0] : null}
  <article class="bento-card plugin-card" class:configured={configured.some((i) => i.enabled)}>
    <div class="plugin-card-head">
      <div class="plugin-title-group">
        <span class="plugin-icon-box" aria-hidden="true">
          {#if meta.logo}
            <img src={meta.logo} alt="" class="plugin-logo" />
          {:else}
            <meta.icon size={16} aria-hidden="true" />
          {/if}
        </span>
        <h4>{displayNameFor(meta)}</h4>
      </div>
      <Badge
        variant={badge.variant}
        text={badge.label}
        size="xs"
        noDot={badge.variant === 'grey'}
      />
    </div>

    <p class="plugin-summary" title={meta.summary}>{meta.summary}</p>

    {#if configured.length > 0}
      <div class="instance-list">
        {#each configured as instance (instance.id)}
          {@render instanceRow(instance)}
        {/each}
      </div>
    {/if}

    <div class="plugin-card-footer">
      {#if editSingle}
        <Button
          variant="ghost"
          size="sm"
          disabled={!registered}
          onclick={() => onOpenEdit(editSingle)}
          ><SlidersHorizontal size={16} aria-hidden="true" />
          Configure
        </Button>
      {:else}
        <Button
          variant={configured.length === 0 ? 'secondary' : 'ghost'}
          size="sm"
          disabled={!registered}
          onclick={() => onOpenAdd(meta.slug)}
          >{#if meta.actionLabel === 'Add'}<Plus
              size={16}
              aria-hidden="true"
            />{:else}<SlidersHorizontal size={16} aria-hidden="true" />{/if}
          {meta.actionLabel}
        </Button>
      {/if}
    </div>
  </article>
{/snippet}

<div class="integrations-workspace" aria-label="Integrations">
  {#if loadError}
    <div class="error-callout" role="alert">
      <CircleAlert size={16} aria-hidden="true" />
      <div class="error-callout-copy">
        <strong>Plugin registry could not be loaded</strong>
        <p>{loadError}</p>
      </div>
      <Button variant="secondary" size="sm" onclick={onRefresh}
        ><RefreshCw size={16} aria-hidden="true" /> Retry</Button
      >
    </div>
  {/if}

  {#if loading && plugins.length === 0}
    <div class="cards-grid" aria-live="polite" aria-busy="true">
      {#each ['s1', 's2', 's3', 's4'] as key (key)}
        <div class="skeleton-card">
          <div class="skeleton-bar title"></div>
          <div class="skeleton-bar body"></div>
        </div>
      {/each}
    </div>
  {:else}
    {#if sectionFilter === 'all' || sectionFilter === 'media'}
      <!-- INTEGRATIONS MODE: Media Servers, Subtitles & Embedded Arr Bar -->
      <section class="bento-card embedded-arr-bar" aria-labelledby="embedded-arr-heading">
        <div class="embedded-bar-left">
          <span class="embedded-icon" aria-hidden="true">
            <Cpu size={16} aria-hidden="true" />
          </span>
          <h2 id="embedded-arr-heading">Embedded Radarr-lite &amp; Sonarr-lite</h2>
          <Badge variant="success" text="Native" size="xs" noDot={false} />
          <span class="bar-divider" aria-hidden="true"></span>
          <span class="bar-meta">
            API Key:
            <strong>{apiKeySet === false ? 'Not set' : 'Set · Hashed'}</strong>
          </span>
          {#if libraryOverview}
            <span class="bar-divider" aria-hidden="true"></span>
            <span class="bar-meta mono">
              {libraryOverview.movies_with_files}/{libraryOverview.movie_count} movies ·
              {libraryOverview.series_count} series ·
              {formatLibrarySize(libraryOverview.total_size_on_disk)}
            </span>
          {/if}
        </div>

        <div class="embedded-bar-actions">
          <a
            class="bar-key-link"
            href={resolve('/settings?tab=general' as '/settings')}
            onclick={(event) => jumpToSettingsTab(event, 'general')}
          >
            <KeyRound size={16} aria-hidden="true" />
            <span>API Key</span>
          </a>
          <Button variant="primary" size="sm" href={resolve('/arr/settings')}
            ><SlidersHorizontal size={16} aria-hidden="true" />
            Profiles, TRaSH &amp; Watchlists
          </Button>
          <Button
            variant="primary"
            accent="var(--cui-info)"
            size="sm"
            loading={refreshing}
            disabled={loading}
            onclick={onRefresh}
            ><RefreshCw size={16} aria-hidden="true" />
            Refresh
          </Button>
        </div>
      </section>

      <section class="category-section" aria-labelledby="section-download-clients">
        <header class="section-header">
          <div class="section-title-row">
            <h3 id="section-download-clients">External download clients (BitTorrent)</h3>
          </div>
        </header>

        <div class="cards-grid">
          {#each DOWNLOAD_CLIENTS as meta (meta.slug)}
            {@render pluginCard(meta)}
          {/each}
        </div>
      </section>

      <section class="category-section" aria-labelledby="section-media-servers">
        <header class="section-header">
          <div class="section-title-row">
            <h3 id="section-media-servers">Media server auto-refresh (Jellyfin &amp; Emby)</h3>
          </div>
        </header>

        <div class="cards-grid">
          {#each MEDIA_SERVERS as meta (meta.slug)}
            {@render pluginCard(meta)}
          {/each}
        </div>
      </section>
    {/if}

    {#if sectionFilter === 'all' || sectionFilter === 'subtitles'}
      <section class="category-section" aria-labelledby="section-subtitles">
        <header class="section-header">
          <div class="section-title-row">
            <h3 id="section-subtitles">Automatic subtitles · Embedded Bazarr-lite (VI &amp; EN)</h3>
          </div>
        </header>

        <div class="cards-grid">
          {#each SUBTITLE_PROVIDERS as meta (meta.slug)}
            {@render pluginCard(meta)}
          {/each}
        </div>
      </section>
    {/if}

    {#if (sectionFilter === 'all' || sectionFilter === 'extra' || (includeExtra && sectionFilter === 'subtitles')) && extraPlugins.length > 0}
      <section class="category-section" aria-labelledby="section-extra-plugins">
        <header class="section-header">
          <div class="section-title-row">
            <h3 id="section-extra-plugins">Additional registered plugins</h3>
            <Badge variant="count" text={`${extraPlugins.length}`} size="xs" />
          </div>
        </header>

        <div class="cards-grid">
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
    gap: var(--cui-space-md);
    width: 100%;
    min-width: 0;
  }

  .embedded-arr-bar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--cui-space-sm);
    padding: 12px 16px;
    border: 1px solid color-mix(in srgb, var(--cui-primary) 30%, var(--cui-line));
    background: var(--cui-surface-1);
  }

  .embedded-bar-left {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.5rem;
    min-width: 0;
  }

  .embedded-icon {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 28px;
    height: 28px;
    border-radius: var(--cui-radius-sm);
    border: 1px solid color-mix(in srgb, var(--cui-primary) 38%, var(--cui-line));
    background: color-mix(in srgb, var(--cui-primary) 12%, var(--cui-surface-1));
    color: var(--cui-primary);
    flex-shrink: 0;
  }

  .embedded-bar-left h2 {
    margin: 0;
    font-family: var(--cui-font-heading);
    font-size: var(--cui-text-sm);
    font-weight: 800;
    color: var(--cui-text-primary);
    letter-spacing: -0.01em;
  }

  .bar-divider {
    width: 1px;
    height: 14px;
    background: var(--cui-line);
  }

  .bar-meta {
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
  }

  .bar-meta strong {
    color: var(--cui-text-primary);
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
  }

  .bar-meta.mono {
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-variant-numeric: tabular-nums;
  }

  .embedded-bar-actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--cui-space-xs);
  }

  .bar-key-link {
    display: inline-flex;
    align-items: center;
    gap: 0.35rem;
    height: 32px;
    padding: 0 0.7rem;
    border: 1px solid color-mix(in srgb, var(--cui-primary) 34%, var(--cui-line));
    border-radius: var(--cui-radius-control);
    background: var(--cui-surface-0);
    color: var(--cui-primary);
    font: 700 var(--cui-text-xs)/1 var(--cui-font-mono);
    text-decoration: none;
    white-space: nowrap;
    transition:
      border-color var(--cui-duration-fast) var(--cui-ease-standard),
      background var(--cui-duration-fast) var(--cui-ease-standard);
  }

  .bar-key-link:hover {
    border-color: var(--cui-primary);
    background: color-mix(in srgb, var(--cui-primary) 12%, var(--cui-surface-0));
  }

  .bar-key-link:focus-visible,
  .instance-identity:focus-visible,
  .icon-action:focus-visible {
    outline: var(--cui-focus-ring);
    outline-offset: var(--cui-focus-offset);
  }

  .error-callout {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--cui-space-sm);
    padding: var(--cui-space-sm) var(--cui-space-md);
    border: 1px solid color-mix(in srgb, var(--cui-danger) 45%, var(--cui-line));
    border-radius: var(--cui-radius-surface);
    background: color-mix(in srgb, var(--cui-danger) 10%, var(--cui-surface-1));
    color: var(--cui-danger);
  }

  .error-callout-copy {
    flex: 1;
    min-width: 220px;
  }

  .error-callout-copy strong {
    font-size: var(--cui-text-sm);
    color: var(--cui-text-primary);
  }

  .error-callout-copy p {
    margin: 2px 0 0;
    font-size: var(--cui-text-xs);
    color: var(--cui-danger);
  }

  .skeleton-card {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-xs);
    padding: var(--cui-space-md);
    border: 1px solid var(--cui-line);
    border-radius: var(--cui-radius-surface);
    background: var(--cui-surface-1);
  }

  .skeleton-bar {
    background: var(--cui-surface-hover);
    border-radius: var(--cui-radius-md);
  }

  .skeleton-bar.title {
    width: 55%;
    height: 16px;
  }

  .skeleton-bar.body {
    width: 85%;
    height: 28px;
  }

  .category-section {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-sm);
  }

  .section-header {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--cui-space-sm);
    padding-bottom: var(--cui-space-xs);
    border-bottom: 1px solid var(--cui-line);
  }

  .section-title-row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--cui-space-xs);
  }

  .section-title-row h3 {
    margin: 0;
    font-family: var(--cui-font-heading);
    font-size: var(--cui-text-sm);
    font-weight: 700;
    color: var(--cui-text-primary);
  }

  .cards-grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(min(100%, 280px), 1fr));
    gap: var(--cui-space-sm);
  }

  .plugin-card {
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
    padding: 14px 16px;
    transition: border-color var(--cui-duration-fast) var(--cui-ease-standard);
  }

  .plugin-card:hover {
    border-color: color-mix(in srgb, var(--cui-primary) 32%, var(--cui-line));
  }

  .plugin-card.configured {
    border-color: color-mix(in srgb, var(--cui-primary) 26%, var(--cui-line));
    background: var(--cui-surface-1);
  }

  .plugin-card-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--cui-space-xs);
  }

  .plugin-title-group {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    min-width: 0;
  }

  .plugin-icon-box {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 30px;
    height: 30px;
    flex-shrink: 0;
    border-radius: var(--cui-radius-sm);
    border: 1px solid var(--cui-line);
    background: var(--cui-surface-1);
    color: var(--cui-primary);
  }

  .plugin-logo {
    width: 18px;
    height: 18px;
    object-fit: contain;
  }

  .plugin-title-group h4 {
    margin: 0;
    font-family: var(--cui-font-heading);
    font-size: var(--cui-text-sm);
    font-weight: 700;
    color: var(--cui-text-primary);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .plugin-summary {
    margin: 0;
    color: var(--cui-text-secondary);
    font-size: var(--cui-text-xs);
    line-height: 1.38;
  }

  .instance-list {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .instance-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 0.4rem;
    padding: 0.3rem 0.5rem;
    border: 1px solid var(--cui-line);
    border-radius: var(--cui-radius-sm);
    background: color-mix(in srgb, var(--cui-surface-0) 72%, transparent);
  }

  .instance-row.disabled {
    opacity: 0.68;
  }

  .instance-row.unhealthy {
    border-color: color-mix(in srgb, var(--cui-danger) 40%, var(--cui-line));
  }

  .instance-identity {
    display: flex;
    align-items: center;
    min-height: 30px;
    gap: 0.4rem;
    min-width: 0;
    flex: 1;
    padding: 0;
    border: 0;
    background: transparent;
    color: inherit;
    text-align: left;
    cursor: pointer;
  }

  .instance-identity:hover:not(:disabled) .instance-name {
    color: var(--cui-primary);
  }

  .health-dot {
    width: 7px;
    height: 7px;
    border-radius: var(--cui-radius-full);
    flex-shrink: 0;
    background: var(--cui-text-tertiary);
  }

  .health-dot.ok {
    background: var(--cui-secondary);
  }

  .health-dot.err {
    background: var(--cui-danger);
  }

  .instance-name {
    color: var(--cui-text-primary);
    font-size: var(--cui-text-xs);
    font-weight: 600;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .instance-actions {
    display: flex;
    align-items: center;
    gap: 2px;
    flex-shrink: 0;
  }

  .icon-action {
    display: inline-grid;
    place-items: center;
    width: 28px;
    height: 28px;
    padding: 0;
    border: 1px solid transparent;
    border-radius: var(--cui-radius-md);
    background: transparent;
    color: var(--cui-text-secondary);
    cursor: pointer;
    transition:
      color var(--cui-duration-fast) var(--cui-ease-standard),
      background var(--cui-duration-fast) var(--cui-ease-standard);
  }

  .icon-action:hover:not(:disabled) {
    background: var(--cui-surface-hover);
    color: var(--cui-primary);
  }

  .icon-action.danger:hover:not(:disabled) {
    color: var(--cui-danger);
  }

  .icon-action:disabled {
    opacity: 0.45;
    cursor: not-allowed;
  }

  .plugin-card-footer {
    display: flex;
    align-items: center;
    justify-content: flex-end;
    margin-top: auto;
    padding-top: 2px;
  }

  @media (max-width: 640px) {
    .cards-grid {
      grid-template-columns: 1fr;
    }

    .bar-divider {
      display: none;
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .bar-key-link,
    .plugin-card,
    .icon-action {
      transition: none;
    }
  }
</style>
