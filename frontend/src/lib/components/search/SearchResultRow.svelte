<script lang="ts">
  import {
    ArrowRight,
    ChevronDown,
    ChevronUp,
    Cloud,
    Download,
    RotateCw,
    Zap,
  } from 'lucide-svelte';
  import { resolve } from '$app/paths';
  import type { ReleaseVerdictDto } from '$lib/api/generated/ReleaseVerdictDto';
  import type { ResultRow } from '$lib/stores/search.reducer';
  import type { TargetDto } from '$lib/api/generated/TargetDto';
  import type { GrabPath } from '$lib/stores/search.paths';
  import { Tag } from '@media-set/core-ui';
  import { byteStyles, formatBytes } from '$lib/utils/format';
  import {
    formatDebridBadgeCode,
    isOpaquePluginUuid,
    normalizeDebridProviderName,
    parseDebridStreamMeta,
  } from '$lib/components/debrid/debridStreamParser';

  let {
    row,
    target,
    choosePath,
    grabbed,
    busy,
    sourceLabels = {},
    verdict = null,
    onGrab,
  }: {
    row: ResultRow;
    target: TargetDto;
    choosePath: boolean;
    grabbed: 'sent' | 'duplicate' | 'error' | undefined;
    busy: boolean;
    sourceLabels?: Record<string, string>;
    verdict?: ReleaseVerdictDto | null;
    onGrab: (candidate: string, path?: GrabPath) => void;
  } = $props();

  let expanded = $state(false);
  let path = $state<GrabPath>('cached');
  const uid = $props.id();
  const candidate = $derived(row.candidates[0]);
  const effectiveVerdict = $derived(verdict ?? row.verdict ?? null);

  function readableSource(id: string): string {
    if (sourceLabels[id]) return sourceLabels[id];
    if (id.toLowerCase().startsWith('fshare')) return 'Fshare';
    return isOpaquePluginUuid(id) ? 'Tracker' : id;
  }

  const uniqueSources = $derived([...new Set(row.sources.map(readableSource))]);
  const streamMeta = $derived(parseDebridStreamMeta(row.name, uniqueSources.join(' ')));
  const displayTitle = $derived(streamMeta.cleanTitle || row.name);

  const effectiveDebridProvider = $derived.by(() => {
    if (row.cache.kind === 'cached') {
      const provider = sourceLabels[row.cache.provider] ?? row.cache.provider;
      return (
        normalizeDebridProviderName(provider) ??
        (choosePath ? 'TorBox' : streamMeta.debridProvider) ??
        (provider && !isOpaquePluginUuid(provider) ? provider : 'Debrid')
      );
    }
    return streamMeta.debridProvider;
  });

  // Addon names may claim a cache hit before the server checks it.
  const isInstantCached = $derived(row.cache.kind === 'cached');

  const isUncachedDebrid = $derived(
    !isInstantCached &&
      (streamMeta.debridCacheState === 'download' ||
        (row.cache.kind === 'not_cached' && streamMeta.debridProvider !== null)),
  );

  const debridBadgeCode = $derived(
    formatDebridBadgeCode(
      normalizeDebridProviderName(effectiveDebridProvider) ?? streamMeta.debridProvider,
      isInstantCached ? 'instant' : isUncachedDebrid ? 'download' : 'unknown',
    ),
  );

  const distinctIndexer = $derived.by(() => {
    const idx = streamMeta.extractedIndexer;
    if (!idx) return null;
    const lowerIdx = idx.toLowerCase();
    return uniqueSources.some((src) => src.toLowerCase().includes(lowerIdx)) ? null : idx;
  });

  const qualityLabel = $derived.by(() => {
    if (effectiveVerdict?.quality_rung) return effectiveVerdict.quality_rung;
    if (row.quality >= 2160) return '2160p 4K';
    if (row.quality >= 1080) return '1080p';
    if (row.quality >= 720) return '720p';
    if (row.quality > 0) return `${row.quality}p`;
    return streamMeta.structuredTags.find((tag) => tag.category === 'resolution')?.label ?? '';
  });

  const releaseTraits = $derived(
    streamMeta.structuredTags.filter((tag) => tag.category !== 'resolution'),
  );

  const effectiveSizeBytes = $derived(row.size_bytes ?? streamMeta.extractedSizeBytes);
  const effectiveSeeders = $derived(row.seeders ?? streamMeta.extractedSeeders);

  const coverage = $derived.by(() => {
    const c = row.coverage;
    if (c.kind === 'season_pack' || c.kind === 'multi_season') {
      const pack =
        c.kind === 'season_pack' ? `Season ${c.season} pack` : `Seasons ${c.seasons.join(', ')}`;
      return `${pack} · ${target.kind === 'episode' ? 'Episode unverified' : 'Contents unverified'}`;
    }
    if (c.kind === 'episodes')
      return `S${String(c.season).padStart(2, '0')}${
        c.episodes.length === 1
          ? `E${String(c.episodes[0]).padStart(2, '0')}`
          : ` · ${c.episodes.length} episodes`
      }`;
    return '';
  });

  const hasDetails = $derived(
    displayTitle !== row.name ||
      Boolean(effectiveVerdict) ||
      uniqueSources.length > 0 ||
      Boolean(coverage) ||
      Boolean(distinctIndexer),
  );
</script>

<article class="release-row" class:new={row.new} aria-label={displayTitle}>
  <div class="release-main">
    <div class="release-info">
      <strong
        id="name-{uid}"
        class="release-title"
        title={row.name !== displayTitle ? row.name : undefined}
      >
        {displayTitle}
      </strong>

      <div class="signals">
        {#if qualityLabel}<b>{qualityLabel}</b>{/if}
        <span
          >{effectiveSizeBytes === null
            ? 'Size unknown'
            : formatBytes(effectiveSizeBytes, byteStyles.results)}</span
        >
        {#if effectiveSeeders !== null}
          <span class:warning={effectiveSeeders === 0}
            >{effectiveSeeders} {effectiveSeeders === 1 ? 'seeder' : 'seeders'}</span
          >
        {/if}
        {#if row.candidates.length > 1}<span>{row.candidates.length} offers</span>{/if}
        {#if isInstantCached}
          <span class="cached"
            ><Zap size={16} aria-hidden="true" />{effectiveDebridProvider ?? 'Debrid'} cached</span
          >
        {:else if row.cache.kind === 'unknown' && streamMeta.debridCacheState === 'instant'}
          <span>{effectiveDebridProvider ?? 'Debrid'} · Cache unverified</span>
        {:else if isUncachedDebrid}
          <span
            ><Cloud size={16} aria-hidden="true" />{effectiveDebridProvider ?? 'Debrid'} cloud</span
          >
        {/if}
        {#if coverage}<span>{coverage}</span>{/if}
        {#if effectiveVerdict}
          <span class:warning={!effectiveVerdict.accepted}>
            {effectiveVerdict.accepted
              ? `${effectiveVerdict.total_score >= 0 ? '+' : ''}${effectiveVerdict.total_score} pts`
              : 'Rejected by profile'}
          </span>
        {/if}
      </div>
      {#if uniqueSources.length || distinctIndexer || releaseTraits.length}
        <div class="metadata">
          {#if uniqueSources.length}<span>{uniqueSources.join(', ')}</span>{/if}
          {#if distinctIndexer}<span>{distinctIndexer}</span>{/if}
          {#each releaseTraits as trait (trait.label)}<Tag
              label={trait.label}
              variant="format"
              size="xs"
            />{/each}
        </div>
      {/if}
    </div>

    <div class="actions">
      {#if hasDetails}
        <button
          type="button"
          class="details-btn"
          onclick={() => (expanded = !expanded)}
          aria-expanded={expanded}
          aria-controls={expanded ? `details-${uid}` : undefined}
          aria-describedby="name-{uid}"
        >
          Details
          {#if expanded}<ChevronUp size={16} aria-hidden="true" />{:else}<ChevronDown
              size={16}
              aria-hidden="true"
            />{/if}
        </button>
      {/if}

      {#if grabbed === 'sent' || grabbed === 'duplicate'}
        <div class="grabbed-cluster" role="status">
          <span class="cached">
            {grabbed === 'sent' ? 'Queued' : 'Already queued'}
          </span>
          <a class="queue-link" href={resolve('/downloads')}
            >Queue <ArrowRight size={16} aria-hidden="true" /></a
          >
        </div>
      {:else}
        {#if choosePath}
          <fieldset class="path-switch" disabled={busy} aria-label="Download transport">
            <label class:selected={path === 'cached'}>
              <input type="radio" name="path-{uid}" value="cached" bind:group={path} />
              <span>{effectiveDebridProvider ?? 'TorBox'}</span>
            </label>
            <label class:selected={path === 'torrent_client'}>
              <input type="radio" name="path-{uid}" value="torrent_client" bind:group={path} />
              <span>Torrent</span>
            </label>
          </fieldset>
        {/if}
        {#if grabbed === 'error'}
          <span role="alert" class="grab-error">Could not queue</span>
        {/if}
        <button
          type="button"
          class="get-btn"
          aria-describedby="name-{uid}"
          disabled={busy || !candidate}
          aria-busy={busy}
          onclick={() => candidate && onGrab(candidate, choosePath ? path : undefined)}
        >
          {#if !busy}{#if grabbed === 'error'}<RotateCw
                size={16}
                aria-hidden="true"
              />{:else}<Download size={16} aria-hidden="true" />{/if}{/if}
          {busy ? 'Queueing…' : grabbed === 'error' ? 'Retry' : 'Download'}
        </button>
      {/if}
    </div>
  </div>

  {#if expanded}
    <div class="details-drawer" id="details-{uid}">
      {#if displayTitle !== row.name}<p>{row.name}</p>{/if}
      <div class="detail-grid">
        <div>
          <small>Sources</small>
          <span>
            {uniqueSources.join(', ') || 'Direct'}{distinctIndexer ? ` · ${distinctIndexer}` : ''}
          </span>
        </div>
        <div>
          <small>Cache status</small>
          <span>
            {isInstantCached
              ? `Instant HTTP via ${effectiveDebridProvider ?? 'Debrid'}`
              : isUncachedDebrid
                ? `Cloud download via ${effectiveDebridProvider ?? 'Debrid'} (uncached)`
                : row.cache.kind === 'not_cached'
                  ? 'Peer / host transfer'
                  : 'Unchecked'}{debridBadgeCode ? ` · ${debridBadgeCode}` : ''}
          </span>
        </div>
        {#if coverage}
          <div>
            <small>Coverage</small>
            <span>{coverage}</span>
          </div>
        {/if}
        {#if effectiveVerdict}
          <div>
            <small>Quality profile</small>
            <span>
              {effectiveVerdict.accepted ? 'Accepted' : 'Rejected'} · {effectiveVerdict.total_score} pts
              ({effectiveVerdict.source_tier.replaceAll('_', ' ')})
            </span>
          </div>
        {/if}
      </div>

      {#if effectiveVerdict && (effectiveVerdict.matched_traits.length > 0 || effectiveVerdict.rejection_reasons.length > 0)}
        <div class="verdict-traits">
          {#each effectiveVerdict.matched_traits as trait, index (index)}
            <span class:warning={trait.points < 0}>
              {trait.label} ({trait.points >= 0 ? `+${trait.points}` : trait.points})
            </span>
          {/each}
          {#each effectiveVerdict.rejection_reasons as reason, index (index)}
            <span class="warning">{reason}</span>
          {/each}
        </div>
      {/if}
    </div>
  {/if}
</article>

<style>
  .release-row {
    container: result-row / inline-size;
    padding: var(--cui-space-sm) var(--cui-space-xs);
    border-bottom: 1px solid var(--cui-line, var(--cui-glass-border));
    overflow-wrap: anywhere;
    font-variant-numeric: tabular-nums;
  }
  @media (hover: hover) {
    .release-row:hover {
      background: var(--cui-surface-hover);
    }
  }
  .release-row.new {
    background: var(--cui-surface-selected);
  }

  .signals b,
  .release-title {
    color: var(--cui-text-primary);
    font-weight: 600;
  }

  .release-main {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--cui-space-md);
  }

  .release-info {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-xxs);
    min-width: 0;
    flex: 1;
  }

  .release-title {
    display: block;
    overflow-wrap: anywhere;
    font-size: var(--cui-text-sm);
    line-height: 1.45;
  }

  .signals,
  .metadata,
  .verdict-traits {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--cui-space-xxs) var(--cui-space-sm);
    color: var(--cui-text-secondary);
    font-size: var(--cui-text-xs);
    line-height: 1.5;
  }

  .signals {
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
  }

  .signals span {
    display: inline-flex;
    align-items: center;
    gap: var(--cui-space-xxs);
  }

  .warning {
    color: var(--cui-warning);
  }

  .actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: flex-end;
    gap: var(--cui-space-xs);
    max-width: 50%;
  }

  .path-switch {
    min-width: 0;
    flex-wrap: wrap;
    display: inline-flex;
    margin: 0;
    padding: 2px;
    border: 1px solid var(--cui-line, var(--cui-glass-border));
    border-radius: min(var(--cui-radius-control, 6px), 6px);
    background: var(--cui-input-bg);
    gap: 2px;
  }

  .path-switch label {
    position: relative;
    display: inline-flex;
    align-items: center;
    min-height: calc(var(--cui-control-height, 40px) - 8px);
    padding: 0 9px;
    border-radius: min(var(--cui-radius-sm, 4px), 4px);
    font: 600 var(--cui-text-xs)/1.35 var(--cui-font-body);
    color: var(--cui-text-secondary);
    cursor: pointer;
  }

  .path-switch label.selected {
    background: color-mix(in srgb, var(--cui-primary) 16%, var(--cui-surface-2));
    color: var(--cui-primary);
  }

  .path-switch input {
    position: absolute;
    opacity: 0;
    pointer-events: none;
  }

  button,
  .queue-link {
    display: inline-flex;
    gap: 6px;
    align-items: center;
    justify-content: center;
  }
  button {
    min-height: var(--cui-control-height, 40px);
    padding: 0 13px;
    border: 1px solid var(--cui-line, var(--cui-glass-border));
    border-radius: min(var(--cui-radius-control, 6px), 6px);
    background: var(--cui-input-bg);
    color: var(--cui-text-secondary);
    font: 600 var(--cui-text-sm) var(--cui-font-body);
    cursor: pointer;
    transition:
      background var(--cui-duration-fast) var(--cui-ease-standard),
      border-color var(--cui-duration-fast) var(--cui-ease-standard),
      color var(--cui-duration-fast) var(--cui-ease-standard);
  }

  .details-btn {
    border-color: transparent;
    background: transparent;
  }

  @media (hover: hover) {
    button:hover:not(:disabled) {
      color: var(--cui-text-primary);
      border-color: var(--cui-glass-border-active);
      background: var(--cui-surface-hover);
    }

    .get-btn:hover:not(:disabled) {
      color: var(--cui-surface-0);
      background: var(--cui-primary);
      border-color: var(--cui-primary);
    }
  }

  .path-switch label:has(input:focus-visible),
  button:focus-visible {
    outline: 2px solid var(--cui-primary);
    outline-offset: 2px;
  }

  button:disabled {
    opacity: 0.45;
    cursor: not-allowed;
  }

  .get-btn {
    color: var(--cui-primary);
    background: color-mix(in srgb, var(--cui-primary) 14%, transparent);
    border-color: color-mix(in srgb, var(--cui-primary) 42%, var(--cui-glass-border));
  }

  .grabbed-cluster {
    display: inline-flex;
    align-items: center;
    gap: var(--cui-space-xs);
    font-size: var(--cui-text-sm);
  }

  .cached {
    color: var(--cui-secondary);
    font-weight: 700;
  }

  .queue-link {
    color: var(--cui-primary);
    text-decoration: none;
    font-weight: 700;
  }

  .queue-link:hover {
    text-decoration: underline;
  }

  .grab-error {
    font-size: var(--cui-text-sm);
    color: var(--cui-danger);
  }

  .details-drawer {
    margin-top: var(--cui-space-sm);
    padding-top: var(--cui-space-sm);
    border-top: 1px solid var(--cui-line, var(--cui-glass-border));
    color: var(--cui-text-secondary);
    font-size: var(--cui-text-sm);
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-xs);
  }

  .detail-grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(160px, 1fr));
    gap: var(--cui-space-xs);
  }

  .detail-grid small {
    display: block;
    font-size: var(--cui-text-xs);
    font-weight: 600;
    color: var(--cui-text-primary);
    margin-block-end: var(--cui-space-xxs);
  }

  @container result-row (width < 690px) {
    button,
    .path-switch label,
    .queue-link {
      min-height: var(--cui-touch-min);
    }

    .release-main {
      flex-direction: column;
      align-items: stretch;
    }

    .actions {
      max-width: 100%;
      width: 100%;
      justify-content: space-between;
    }

    .get-btn {
      flex: 1;
      min-height: var(--cui-touch-min);
    }
  }
  @media (prefers-reduced-motion: reduce) {
    button {
      transition: none;
    }
  }
</style>
