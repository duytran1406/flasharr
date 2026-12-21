<script lang="ts">
  import {
    ArrowRight,
    ChevronDown,
    ChevronUp,
    Cloud,
    Download,
    RotateCw,
    Server,
    Zap,
  } from 'lucide-svelte';
  import { resolve } from '$app/paths';
  import { Badge } from '@media-set/core-ui';
  import type { ReleaseVerdictDto } from '$lib/api/generated/ReleaseVerdictDto';
  import type { ResultRow } from '$lib/stores/search.reducer';
  import type { TargetDto } from '$lib/api/generated/TargetDto';
  import type { GrabPath } from '$lib/stores/search.paths';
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
      return (
        normalizeDebridProviderName(row.cache.provider) ??
        streamMeta.debridProvider ??
        (row.cache.provider || 'Debrid')
      );
    }
    return streamMeta.debridProvider;
  });

  const isInstantCached = $derived(
    row.cache.kind === 'cached' || streamMeta.debridCacheState === 'instant',
  );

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
    if (c.kind === 'season_pack')
      return target.kind === 'episode' && target.season === c.season
        ? `SEASON PACK · S${String(target.season).padStart(2, '0')}E${String(target.episode).padStart(2, '0')}`
        : `SEASON ${String(c.season).padStart(2, '0')} PACK`;
    if (c.kind === 'multi_season') return `SEASONS ${c.seasons.join(', ')}`;
    if (c.kind === 'episodes')
      return `S${String(c.season).padStart(2, '0')}${
        c.episodes.length === 1
          ? `E${String(c.episodes[0]).padStart(2, '0')}`
          : ` · ${c.episodes.length} EP`
      }`;
    return '';
  });

  const hasDetails = $derived(
    Boolean(effectiveVerdict) ||
      uniqueSources.length > 0 ||
      Boolean(coverage) ||
      Boolean(distinctIndexer),
  );
</script>

<article class="release-card" class:new={row.new} aria-label={displayTitle}>
  <div class="release-main">
    <div class="release-info">
      <strong class="release-title" title={row.name !== displayTitle ? row.name : undefined}>
        {displayTitle}
      </strong>

      <div class="badge-row">
        {#if isInstantCached}
          <Badge
            variant="success"
            size="xs"
            noDot
            title={debridBadgeCode
              ? `${debridBadgeCode} · Instant Debrid cached stream`
              : 'Instant Debrid cached stream'}
            ><Zap size={14} aria-hidden="true" />{effectiveDebridProvider ?? 'Debrid'} Instant</Badge
          >
        {:else if isUncachedDebrid}
          <Badge variant="info" size="xs" noDot title="Uncached — downloads to Debrid cloud first"
            ><Cloud size={14} aria-hidden="true" />{effectiveDebridProvider ?? 'Debrid'} Cloud</Badge
          >
        {/if}
        {#each uniqueSources as sourceName (sourceName)}
          <Badge variant="source" size="xs" text={sourceName} />
        {/each}
        {#if distinctIndexer}
          <span class="pill pill-indexer" title="Tracker / indexer origin">
            <Server size={14} aria-hidden="true" />{distinctIndexer}
          </span>
        {/if}
        {#if qualityLabel}
          <span class="pill pill-quality">{qualityLabel}</span>
        {/if}
        {#if coverage}
          <span class="pill pill-coverage">{coverage}</span>
        {/if}
        {#each releaseTraits as trait (trait.label)}
          <span
            class="pill"
            class:pill-lang={trait.category === 'language'}
            class:pill-hdr={trait.category === 'hdr'}
            class:pill-codec={trait.category === 'video'}
            class:pill-audio={trait.category === 'audio'}
          >
            {trait.label}
          </span>
        {/each}
        {#if effectiveVerdict}
          <span
            class="pill"
            class:pill-verdict-ok={effectiveVerdict.accepted}
            class:pill-verdict-veto={!effectiveVerdict.accepted}
            title={effectiveVerdict.accepted
              ? `Accepted by profile (${effectiveVerdict.total_score} pts)`
              : effectiveVerdict.rejection_reasons.join(' · ')}
          >
            {effectiveVerdict.accepted
              ? `${effectiveVerdict.total_score >= 0 ? '+' : ''}${effectiveVerdict.total_score} PTS`
              : 'PROFILE VETO'}
          </span>
        {/if}
      </div>

      <div class="signals">
        {#if debridBadgeCode}
          <span class="debrid-code" class:instant={isInstantCached}>{debridBadgeCode}</span>
        {/if}
        {#if effectiveSizeBytes !== null}
          <span>{formatBytes(effectiveSizeBytes, byteStyles.results)}</span>
        {:else}
          <span>Size unknown</span>
        {/if}
        {#if effectiveSeeders !== null}
          <span class:low-seed={effectiveSeeders === 0}>{effectiveSeeders} seeders</span>
        {/if}
        {#if row.candidates.length > 1}
          <span>{row.candidates.length} offers</span>
        {/if}
      </div>
    </div>

    <div class="actions">
      {#if hasDetails}
        <button
          type="button"
          class="details-btn"
          onclick={() => (expanded = !expanded)}
          aria-expanded={expanded}
        >
          {expanded ? 'Hide' : 'Why'}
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
          <fieldset class="path-switch" aria-label="Download transport">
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
          <span role="alert" class="grab-error">Failed</span>
        {/if}
        <button
          type="button"
          class="get-btn"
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
    <div class="details-drawer">
      <div class="detail-grid">
        <div>
          <small>SOURCES</small>
          <span>
            {uniqueSources.join(', ') || 'Direct'}{distinctIndexer ? ` · ${distinctIndexer}` : ''}
          </span>
        </div>
        <div>
          <small>CACHE STATUS</small>
          <span>
            {isInstantCached
              ? `Instant HTTP via ${effectiveDebridProvider ?? 'Debrid'}`
              : isUncachedDebrid
                ? `Cloud download via ${effectiveDebridProvider ?? 'Debrid'} (uncached)`
                : row.cache.kind === 'not_cached'
                  ? 'Peer / host transfer'
                  : 'Unchecked'}
          </span>
        </div>
        {#if coverage}
          <div>
            <small>COVERAGE</small>
            <span>{coverage}</span>
          </div>
        {/if}
        {#if effectiveVerdict}
          <div>
            <small>QUALITY PROFILE VERDICT</small>
            <span>
              {effectiveVerdict.accepted ? 'Accepted' : 'Rejected'} · {effectiveVerdict.total_score} pts
              ({effectiveVerdict.source_tier.replaceAll('_', ' ')})
            </span>
          </div>
        {/if}
      </div>

      {#if effectiveVerdict && (effectiveVerdict.matched_traits.length > 0 || effectiveVerdict.rejection_reasons.length > 0)}
        <div class="verdict-traits">
          {#each effectiveVerdict.matched_traits as trait (trait.label)}
            <span class="trait-chip" class:negative={trait.points < 0}>
              {trait.label} ({trait.points >= 0 ? `+${trait.points}` : trait.points})
            </span>
          {/each}
          {#each effectiveVerdict.rejection_reasons as reason (reason)}
            <span class="trait-chip veto">{reason}</span>
          {/each}
        </div>
      {/if}
    </div>
  {/if}
</article>

<style>
  .release-card {
    container: result-row / inline-size;
    padding: var(--cui-space-sm) var(--cui-space-xs);
    border-bottom: 1px solid var(--cui-glass-border);
    overflow-wrap: anywhere;
    font-variant-numeric: tabular-nums;
  }
  @media (hover: hover) {
    .release-card:hover {
      background: var(--cui-surface-hover);
    }
  }
  .release-card.new {
    background: var(--cui-surface-selected);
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
    gap: 0.35rem;
    min-width: 0;
    flex: 1;
  }

  .release-title {
    display: block;
    overflow-wrap: anywhere;
    color: var(--cui-text-primary);
    font-size: var(--cui-text-sm);
    font-weight: 700;
    line-height: 1.35;
  }

  .badge-row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 5px;
  }

  .badge-row :global(.badge),
  .pill {
    max-width: 100%;
    white-space: normal;
    font-size: var(--cui-text-xs);
    letter-spacing: normal;
    line-height: 1.35;
  }
  .pill {
    display: inline-flex;
    gap: 4px;
    align-items: center;
    padding: 2px 5px;
    font-weight: 600;
    color: var(--cui-text-secondary);
  }
  .pill-coverage,
  .pill-quality {
    color: var(--cui-primary);
  }
  .pill-indexer,
  .pill-codec,
  .pill-audio {
    color: var(--cui-text-primary);
  }
  .pill-lang,
  .pill-verdict-ok {
    color: var(--cui-secondary);
  }
  .pill-hdr {
    color: var(--cui-gold);
  }
  .pill-verdict-veto {
    color: var(--cui-danger);
  }
  .pill-verdict-ok,
  .pill-verdict-veto {
    background: color-mix(in srgb, currentColor 10%, transparent);
    border-radius: var(--cui-radius-sm);
  }

  .signals {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--cui-space-sm);
    font: 600 var(--cui-text-xs)/1.2 var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    color: var(--cui-text-secondary);
  }

  .signals span + span::before {
    content: '·';
    margin-right: var(--cui-space-sm);
    opacity: 0.55;
  }

  .signals .debrid-code {
    color: var(--cui-info);
    font-weight: 800;
  }

  .signals .debrid-code.instant {
    color: var(--cui-secondary);
  }

  .signals .low-seed {
    color: var(--cui-danger);
  }

  .actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: flex-end;
    gap: 0.45rem;
    max-width: 50%;
  }

  .path-switch {
    min-width: 0;
    flex-wrap: wrap;
    display: inline-flex;
    margin: 0;
    padding: 2px;
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-control, 8px);
    background: var(--cui-input-bg);
    gap: 2px;
  }

  .path-switch label {
    position: relative;
    display: inline-flex;
    align-items: center;
    min-height: 32px;
    padding: 0 9px;
    border-radius: 6px;
    font: 700 var(--cui-text-xs)/1 var(--cui-font-mono);
    text-transform: uppercase;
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
    min-height: 36px;
    padding: 0 13px;
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-control, 8px);
    background: var(--cui-input-bg);
    color: var(--cui-text-secondary);
    font: 600 var(--cui-text-sm) var(--cui-font-body);
    cursor: pointer;
    transition:
      background var(--cui-duration-fast) var(--cui-ease-standard),
      border-color var(--cui-duration-fast) var(--cui-ease-standard),
      color var(--cui-duration-fast) var(--cui-ease-standard);
  }

  button:hover:not(:disabled) {
    color: var(--cui-text-primary);
    border-color: var(--cui-glass-border-active);
    background: var(--cui-surface-hover);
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

  .get-btn:hover:not(:disabled) {
    color: var(--cui-surface-0);
    background: var(--cui-primary);
    border-color: var(--cui-primary);
  }

  .grabbed-cluster {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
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
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    color: var(--cui-danger);
  }

  .details-drawer {
    margin-top: var(--cui-space-sm);
    padding-top: var(--cui-space-sm);
    border-top: 1px solid var(--cui-glass-border);
    display: flex;
    flex-direction: column;
    gap: 0.45rem;
  }

  .detail-grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(160px, 1fr));
    gap: 0.5rem;
    font-size: 0.75rem;
    color: var(--cui-text-secondary);
  }

  .detail-grid small {
    display: block;
    font: 800 var(--cui-text-xs)/1.2 var(--cui-font-mono);
    letter-spacing: 0.08em;
    color: var(--cui-text-secondary);
    margin-bottom: 2px;
  }

  .verdict-traits {
    display: flex;
    flex-wrap: wrap;
    gap: 5px;
  }

  .trait-chip {
    padding: 2px 8px;
    border-radius: var(--cui-radius-full);
    font: 700 var(--cui-text-xs)/1.3 var(--cui-font-mono);
    background: color-mix(in srgb, var(--cui-secondary) 12%, var(--cui-surface-1));
    border: 1px solid color-mix(in srgb, var(--cui-secondary) 36%, transparent);
    color: var(--cui-secondary);
  }

  .trait-chip.negative,
  .trait-chip.veto {
    background: color-mix(in srgb, var(--cui-danger) 12%, var(--cui-surface-1));
    border-color: color-mix(in srgb, var(--cui-danger) 36%, transparent);
    color: var(--cui-danger);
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
</style>
