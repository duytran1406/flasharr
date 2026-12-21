<script lang="ts">
  import { Zap } from 'lucide-svelte';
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
    results?: SmartSearchResponseLike | null;
    active?: SourceFilter;
    onSelect?: (source: SourceFilter) => void;
  }

  let { results = null, active = 'all', onSelect }: Props = $props();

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

  /** Per-provider health lines shown under "Source diagnostics". */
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
      return [{ key, label, details, addons, failedAddonNames }];
    }),
  );

  const unreachableAddons = $derived(
    diagnostics
      .flatMap((item) => item.failedAddonNames)
      .filter((name, index, list) => list.indexOf(name) === index),
  );
</script>

<div class="source-bar">
  <div class="source-pills" role="group" aria-label="Filter search results by source">
    {#each tabs as [key, label] (key)}
      <button
        type="button"
        class="source-pill"
        class:debrid-pill={key === 'debrid'}
        class:active={normalizedActive === key}
        aria-pressed={normalizedActive === key}
        onclick={() => onSelect?.(key)}
      >
        {#if key === 'debrid'}<Zap size={16} aria-hidden="true" />{/if}<span>{label}</span>
        <strong>{counts[key] ?? 0}</strong>
      </button>
    {/each}
  </div>

  {#if debridTelemetry.instantCount > 0 || debridTelemetry.cloudCount > 0 || unreachableAddons.length > 0}
    <div class="debrid-telemetry" aria-label="Debrid stream cache summary">
      {#if debridTelemetry.instantCount > 0}
        <span
          class="telemetry-chip instant-chip"
          title="Cached on Debrid — starts downloading immediately over direct HTTP"
        >
          <Zap size={16} aria-hidden="true" />
          {debridTelemetry.instantCount} Instant Cache
        </span>
      {/if}
      {#each debridTelemetry.badges as [badge, count] (badge)}
        <span class="telemetry-chip code-chip" class:is-plus={badge.endsWith('+')}>
          {badge} <b>{count}</b>
        </span>
      {/each}
      {#if unreachableAddons.length > 0}
        <span class="telemetry-chip warn-chip" title={unreachableAddons.join(', ')}>
          Unreachable: {unreachableAddons.slice(0, 2).join(', ')}{unreachableAddons.length > 2
            ? ` +${unreachableAddons.length - 2}`
            : ''}
        </span>
      {/if}
    </div>
  {/if}
</div>

{#if diagnostics.length > 0}
  <details class="source-status">
    <summary>Source &amp; indexer health</summary>
    <ul>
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
  </details>
{/if}

<style>
  .source-bar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--cui-space-sm);
    margin: 0.25rem 0 0.75rem;
  }

  .source-pills {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
  }

  .source-pill {
    overflow-wrap: anywhere;
    min-height: 36px;
    padding: 0.35rem 0.75rem;
    display: inline-flex;
    align-items: center;
    gap: 0.45rem;
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-control, 8px);
    background: var(--cui-input-bg);
    color: var(--cui-text-secondary);
    cursor: pointer;
    font: 600 var(--cui-text-sm) var(--cui-font-body);
    font-variant-numeric: tabular-nums;
    transition:
      background var(--cui-duration-fast) var(--cui-ease-standard),
      border-color var(--cui-duration-fast) var(--cui-ease-standard),
      color var(--cui-duration-fast) var(--cui-ease-standard);
  }

  .source-pill strong {
    color: var(--cui-text-tertiary);
    font-weight: 800;
  }

  .source-pill:hover:not(.active) {
    background: var(--cui-surface-hover);
    color: var(--cui-text-primary);
    border-color: var(--cui-glass-border-active);
  }

  .source-pill.active {
    background: color-mix(in srgb, var(--cui-primary) 15%, var(--cui-surface-2));
    border-color: color-mix(in srgb, var(--cui-primary) 44%, var(--cui-glass-border));
    color: var(--cui-primary);
  }

  .source-pill.active strong {
    color: var(--cui-primary);
  }

  .source-pill.debrid-pill.active {
    background: color-mix(in srgb, var(--cui-secondary) 15%, var(--cui-surface-2));
    border-color: color-mix(in srgb, var(--cui-secondary) 44%, var(--cui-glass-border));
    color: var(--cui-secondary);
  }

  .source-pill.debrid-pill.active strong {
    color: var(--cui-secondary);
  }

  .source-pill:focus-visible {
    outline: 2px solid var(--cui-primary);
    outline-offset: 2px;
  }

  .debrid-telemetry {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 5px;
  }

  .telemetry-chip {
    overflow-wrap: anywhere;
    display: inline-flex;
    align-items: center;
    gap: 4px;
    padding: 3px 8px;
    border-radius: var(--cui-radius-sm, 6px);
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-surface-2);
    color: var(--cui-text-secondary);
    font: 700 var(--cui-text-xs)/1.2 var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    letter-spacing: 0.04em;
  }

  .instant-chip,
  .code-chip.is-plus {
    color: var(--cui-secondary);
    border-color: color-mix(in srgb, var(--cui-secondary) 36%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-secondary) 10%, var(--cui-surface-1));
  }

  .warn-chip {
    color: var(--cui-gold);
    border-color: color-mix(in srgb, var(--cui-gold) 36%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-gold) 10%, var(--cui-surface-1));
  }

  .source-status {
    max-width: 42rem;
    margin: 0.35rem 0 0;
    color: var(--cui-gold);
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    font-size: var(--cui-text-xs);
  }

  .source-status summary {
    padding-block: 8px;
    cursor: pointer;
  }

  .source-status > ul {
    max-height: 8rem;
    margin: 0.35rem 0 0;
    padding-left: 1.1rem;
    overflow: auto;
    overscroll-behavior: contain;
  }

  .source-status li {
    overflow-wrap: anywhere;
  }

  .addon-statuses {
    max-height: 6rem;
    margin: 0.25rem 0;
    padding-left: 1rem;
    overflow: auto;
    overscroll-behavior: contain;
    color: var(--cui-text-secondary);
  }

  @media (max-width: 640px) {
    .source-pill {
      min-height: var(--cui-touch-min);
    }
  }
</style>
