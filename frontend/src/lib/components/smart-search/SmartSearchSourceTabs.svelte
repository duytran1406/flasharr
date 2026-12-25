<script lang="ts">
  import type { Snippet } from 'svelte';
  import type { SourceRow } from '$lib/stores/search.reducer';
  import { Link2, Sparkles, Zap } from 'lucide-svelte';
  import { Button, PrimaryButton } from '@media-set/core-ui';
  import {
    availableSourceTabs,
    collectResultFiles,
    resultSource,
    type SmartSearchAddonDiagnosticLike,
    type SmartSearchResponseLike,
    type SourceFilter,
  } from './resultUtils';
  import {
    formatDebridBadgeCode,
    normalizeDebridProviderName,
    parseDebridStreamMeta,
  } from '$lib/components/debrid/debridStreamParser';

  interface Props {
    children: Snippet;
    onManualAdd?: () => void;
    onSmartGrab?: () => void;
    onClearCache?: () => void;
    cacheLabel?: string | null;
    results?: SmartSearchResponseLike | null;
    sourceStatuses?: SourceRow[];
    active?: SourceFilter;
    onSelect?: (source: SourceFilter) => void;
  }

  let {
    results = null,
    sourceStatuses = [],
    active = 'all',
    onSelect,
    onManualAdd,
    onSmartGrab,
    cacheLabel = null,
    children,
  }: Props = $props();
  const uid = $props.id();

  const allFiles = $derived(collectResultFiles(results));

  const counts = $derived.by(() => {
    const tally: Record<string, number> = { all: allFiles.length };
    for (const file of allFiles) {
      const src = resultSource(file);
      tally[src] = (tally[src] ?? 0) + 1;
    }
    return tally;
  });

  const debridTelemetry = $derived.by(() => {
    let instantCount = 0;
    let cloudCount = 0;
    const badgeCounts: Record<string, number> = {};
    const providers: string[] = [];

    for (const file of allFiles) {
      const parsed = parseDebridStreamMeta(
        file.raw_title ?? file.name ?? '',
        String(file.origin_provider ?? file.provider ?? ''),
      );
      const isInstant =
        file.cached === true ||
        file.availability === 'cached' ||
        file.debrid_cache_state === 'instant' ||
        parsed.debridCacheState === 'instant';
      const isCloud =
        !isInstant &&
        (file.debrid_cache_state === 'download' || parsed.debridCacheState === 'download');

      const provider =
        file.debrid_provider ??
        normalizeDebridProviderName(file.origin_provider ?? file.originProvider ?? file.provider) ??
        parsed.debridProvider ??
        (isInstant && resultSource(file) === 'debrid' ? 'TorBox' : null);

      if (provider && !providers.includes(provider)) providers.push(provider);

      const badge =
        file.debrid_badge ??
        formatDebridBadgeCode(provider, isInstant ? 'instant' : isCloud ? 'download' : 'unknown');

      if (isInstant) {
        instantCount += 1;
        if (badge) badgeCounts[badge] = (badgeCounts[badge] ?? 0) + 1;
      } else if (isCloud) {
        cloudCount += 1;
        if (badge) badgeCounts[badge] = (badgeCounts[badge] ?? 0) + 1;
      }
    }

    const hasMultiDebrid = providers.length > 1 || providers.some((p) => p !== 'TorBox');

    return {
      instantCount,
      cloudCount,
      hasMultiDebrid,
      badges: Object.entries(badgeCounts),
    };
  });

  const tabs = $derived(
    availableSourceTabs({ sources: counts }).map(([key, label]): [SourceFilter, string] => {
      if (key === 'debrid') {
        return [key, debridTelemetry.hasMultiDebrid ? 'Debrid' : 'TorBox'];
      }
      return [key, label];
    }),
  );

  const normalizedActive = $derived(
    active === 'best' || !tabs.some(([key]) => key === active) ? 'all' : active,
  );

  /** Per-provider health lines shown under "Source health". */
  const diagnostics = $derived(
    (['fshare', 'torrent', 'stremio', 'torbox'] as const).flatMap((key) => {
      const status = results?.sources?.[key];
      if (!status || typeof status !== 'object') return [];
      const label =
        key === 'fshare'
          ? 'Fshare VIP Catalog'
          : key === 'torrent'
            ? 'Trackers & Indexers'
            : key === 'stremio'
              ? 'Stremio Addons'
              : 'TorBox Debrid';
      const telemetry = status.telemetry;
      const byHealth = telemetry?.byHealth ?? telemetry?.by_health ?? {};
      const byFailure = telemetry?.byFailureClass ?? telemetry?.by_failure_class ?? {};
      const details = [
        status.message || status.state,
        ...Object.entries(byHealth).map(([name, count]) => `${count} ${name}`),
        ...Object.entries(byFailure).map(([name, count]) => `${count} ${name}`),
        telemetry?.truncated ? 'details limited' : '',
      ]
        .filter(Boolean)
        .join(' · ');
      const addons: string[] = (status.addons ?? [])
        .slice(0, 64)
        .map((addon: SmartSearchAddonDiagnosticLike) =>
          [
            addon.name || addon.id || 'Addon',
            addon.health,
            `${addon.resultCount ?? addon.result_count ?? 0} results`,
            `${addon.elapsedMs ?? addon.elapsed_ms ?? 0} ms`,
            addon.failureClass ?? addon.failure_class,
          ]
            .filter(Boolean)
            .join(' · '),
        );
      const failedAddonNames = (status.addons ?? [])
        .filter((addon: SmartSearchAddonDiagnosticLike) => {
          const failure = addon.failureClass ?? addon.failure_class;
          const health = (addon.health ?? '').toLowerCase();
          return (
            Boolean(failure) ||
            health === 'failed' ||
            health === 'timed_out' ||
            health === 'unhealthy'
          );
        })
        .map((addon: SmartSearchAddonDiagnosticLike) => addon.name || addon.id || 'Addon');
      return [
        {
          key,
          label,
          details,
          addons,
          failedAddonNames,
          unavailable:
            Object.values(byFailure).some((count) => count > 0) ||
            ['failed', 'timed_out', 'error', 'timeout', 'unhealthy'].includes(
              (status.state ?? '').toLowerCase(),
            ),
        },
      ];
    }),
  );

  const sourcesUnavailable = $derived(
    sourceStatuses.some((source) => source.state === 'failed' || source.state === 'timed_out') ||
      diagnostics.some((item) => item.unavailable || item.failedAddonNames.length > 0),
  );
  const showDiagnostics = $derived(
    sourceStatuses.length > 0 ||
      diagnostics.length > 0 ||
      debridTelemetry.instantCount > 0 ||
      debridTelemetry.cloudCount > 0,
  );
</script>

<div class="source-bar">
  <div
    class="source-filters"
    role="group"
    aria-label="Filter releases across entire search by source"
  >
    {#each tabs as [key, label] (key)}
      <button
        type="button"
        aria-controls={uid}
        aria-pressed={normalizedActive === key}
        title={`${counts[key] ?? 0} releases across the entire search`}
        onclick={() => onSelect?.(key)}
      >
        {#if key === 'debrid'}<Zap size={14} aria-hidden="true" />{/if}
        <span>{label}</span>
        <strong>{counts[key] ?? 0}</strong>
      </button>
    {/each}
  </div>
  <div class="source-actions">
    {#if onManualAdd}
      <Button variant="ghost" size="sm" onclick={onManualAdd}>
        <Link2 size={15} aria-hidden="true" /> Add Fshare URL
      </Button>
    {/if}
    {#if onSmartGrab}
      <PrimaryButton size="md" onclick={onSmartGrab}>
        <Sparkles size={15} aria-hidden="true" /> Build season plan
      </PrimaryButton>
    {/if}
  </div>
</div>

<div class="status-meta-row">
  <p class="count-scope">
    Source counts cover the entire search.{#if cacheLabel}
      · {cacheLabel}{/if}
  </p>

  {#if showDiagnostics}
    <details class="source-status" class:has-warning={sourcesUnavailable}>
      <summary>
        {#if sourcesUnavailable}<span class="source-warning">Some sources unavailable</span> ·
        {/if}Source health
      </summary>
      <div class="diagnostics-body">
        {#if debridTelemetry.instantCount > 0 || debridTelemetry.cloudCount > 0}
          <p class="cache-summary">
            {debridTelemetry.instantCount} instant cache · {debridTelemetry.cloudCount} cloud download
            {#each debridTelemetry.badges as [badge, count] (badge)}
              · {badge}: {count}{/each}
          </p>
        {/if}
        <ul>
          {#each sourceStatuses as source (source.source)}
            <li>
              <strong>{source.label}</strong>: {source.state.replaceAll('_', ' ')}
              {#if source.count !== undefined}
                · {source.count} result{source.count === 1 ? '' : 's'}{/if}
              {#if source.message}
                · {source.message}{/if}
            </li>
          {/each}
          {#each diagnostics as item (item.key)}
            <li>
              <strong>{item.label}</strong>: {item.details}
              {#if item.addons.length > 0}
                <ul class="addon-statuses">
                  {#each item.addons as addon, idx (`${addon}-${idx}`)}
                    <li>{addon}</li>
                  {/each}
                </ul>
              {/if}
            </li>
          {/each}
        </ul>
      </div>
    </details>
  {/if}
</div>

<div id={uid}>
  {@render children()}
</div>

<style>
  .source-bar,
  .source-actions,
  .source-filters,
  .source-filters button {
    display: flex;
    align-items: center;
    gap: var(--cui-space-xs);
  }
  .source-bar {
    flex-wrap: wrap;
    justify-content: space-between;
    gap: var(--cui-space-sm);
    padding-bottom: var(--cui-space-sm);
    border-bottom: 1px solid var(--cui-line);
  }
  .source-filters {
    --sf-edge: var(--cui-control-border);
    min-width: 0;
    max-width: 100%;
    overflow-x: auto;
    padding: 3px;
    border: 1px solid var(--sf-edge);
    border-radius: 0;
    clip-path: var(--cui-chamfer-sm);
    background:
      linear-gradient(135deg, var(--sf-edge) 0 5.5px, transparent 5.8px),
      linear-gradient(315deg, var(--sf-edge) 0 5.5px, transparent 5.8px),
      var(--cui-control-inset);
    background-origin: border-box;
    box-shadow: inset 0 2px 4px var(--cui-shadow-color);
  }
  .source-filters button {
    flex-shrink: 0;
    justify-content: center;
    min-height: 32px;
    padding: 0 12px;
    border: 0;
    border-radius: 0;
    clip-path: var(--cui-chamfer-xs);
    color: var(--cui-text-secondary);
    background: transparent;
    font: inherit;
    font-size: var(--cui-text-xs);
    font-weight: 700;
    letter-spacing: 0.03em;
    cursor: pointer;
    transition:
      background-color var(--cui-duration-fast) var(--cui-ease-out),
      color var(--cui-duration-fast) var(--cui-ease-out),
      box-shadow var(--cui-duration-fast) var(--cui-ease-out);
  }
  @media (pointer: coarse) {
    .source-filters button {
      min-height: var(--cui-touch-min);
    }
  }
  .source-filters button[aria-pressed='true'] {
    color: var(--cui-primary);
    background: color-mix(in srgb, var(--cui-primary) 16%, var(--cui-surface-2));
    box-shadow:
      inset 0 1px 0 color-mix(in srgb, var(--cui-primary) 24%, transparent),
      0 0 10px color-mix(in srgb, var(--cui-primary) 18%, transparent);
  }
  .source-filters button:focus-visible {
    outline: 2px solid var(--cui-primary);
    outline-offset: -2px;
  }
  .source-filters strong {
    font: 600 var(--cui-text-xs) var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    opacity: 0.85;
  }
  .source-actions {
    flex-wrap: wrap;
    margin-inline-start: auto;
  }
  .status-meta-row {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-start;
    justify-content: space-between;
    gap: var(--cui-space-xs) var(--cui-space-md);
    margin-top: var(--cui-space-xs);
  }
  .count-scope {
    margin: 0;
    padding-block: 4px;
    color: var(--cui-text-tertiary);
    font-family: var(--cui-font-mono);
    font-size: 0.68rem;
  }
  .source-status {
    color: var(--cui-text-secondary);
    font-size: var(--cui-text-xs);
    overflow-wrap: anywhere;
    max-width: 100%;
  }
  .source-status[open] {
    width: 100%;
  }
  summary {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    cursor: pointer;
    padding: 3px 9px;
    border: 1px solid var(--cui-line-strong);
    border-radius: 0;
    clip-path: var(--cui-chamfer-xs);
    background: var(--cui-surface-2);
    font-family: var(--cui-font-mono);
    font-size: 0.68rem;
    font-weight: 600;
    color: var(--cui-text-secondary);
    list-style: none;
  }
  .source-status.has-warning summary {
    border-color: color-mix(in srgb, var(--cui-warning) 45%, var(--cui-line-strong));
  }
  .diagnostics-body {
    margin-top: var(--cui-space-xs);
    padding: var(--cui-space-sm) var(--cui-space-md);
    border: 1px solid var(--cui-line);
    border-radius: 0;
    clip-path: var(--cui-chamfer-sm);
    background: var(--cui-surface-1);
  }
  .source-warning {
    color: var(--cui-warning);
  }
  @media (hover: hover) {
    summary:hover,
    .source-filters button:hover {
      color: var(--cui-text-primary);
    }
  }
  .cache-summary {
    margin: 0 0 var(--cui-space-sm);
  }
  ul {
    margin: 0;
    padding-inline-start: var(--cui-space-md);
  }
  li {
    margin-bottom: var(--cui-space-xs);
  }
  @media (prefers-reduced-motion: reduce) {
    .source-filters button {
      transition: none;
    }
  }
</style>
