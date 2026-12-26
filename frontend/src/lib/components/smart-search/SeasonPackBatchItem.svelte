<script lang="ts">
  import { Badge, Button, Disclosure, PrimaryButton } from '@media-set/core-ui';
  import { Info, Package, TriangleAlert, Zap } from 'lucide-svelte';
  import {
    formatResultSize,
    releaseSummary,
    resultSource,
    type RawSearchResult,
  } from './resultUtils';

  interface Props {
    file: RawSearchResult;
    season: number;
    totalSeasonEpisodes?: number | null;
    expectedEpisodeNumbers?: number[];
    rank?: number;
    isGrabbing?: boolean;
    onGrabPack?: (file: RawSearchResult, event: MouseEvent) => void;
    onGrabFile?: (file: RawSearchResult, event: MouseEvent) => void;
    onDetails?: (file: RawSearchResult) => void;
  }

  let {
    file,
    season,
    totalSeasonEpisodes = null,
    expectedEpisodeNumbers = [],
    rank,
    isGrabbing = false,
    onGrabPack,
    onGrabFile,
    onDetails,
  }: Props = $props();

  const panelId = $props.id();
  let filesOpen = $state(false);

  const summary = $derived(releaseSummary(file));
  const packFiles = $derived(file.packFiles ?? []);
  const src = $derived(resultSource(file));
  const isCached = $derived(
    file.cached === true ||
      file.availability === 'cached' ||
      file.debrid_cache_state === 'instant',
  );
  const isDebrid = $derived(src === 'debrid' || isCached);
  const isRejected = $derived(file.verdict !== null && file.verdict !== undefined && !file.verdict.accepted);

  const verifiedEpisodes = $derived.by(() => {
    const set = new Set<number>();
    for (const ep of file.coveredEpisodes ?? []) {
      if (Number.isInteger(ep) && ep > 0) set.add(ep);
    }
    for (const pf of packFiles) {
      for (const ep of pf.episodes ?? []) {
        if (Number.isInteger(ep) && ep > 0) set.add(ep);
      }
    }
    return [...set].sort((a, b) => a - b);
  });

  const expectedEps = $derived.by(() => {
    if (expectedEpisodeNumbers.length > 0) {
      return [...new Set(expectedEpisodeNumbers.filter((n) => Number.isInteger(n) && n > 0))].sort(
        (a, b) => a - b,
      );
    }
    if (totalSeasonEpisodes != null && totalSeasonEpisodes > 0) {
      return Array.from({ length: totalSeasonEpisodes }, (_, i) => i + 1);
    }
    return [];
  });

  const effectiveTotal = $derived(
    totalSeasonEpisodes != null && totalSeasonEpisodes > 0
      ? totalSeasonEpisodes
      : expectedEps.length > 0
        ? expectedEps.length
        : null,
  );

  const missingEpisodes = $derived(
    verifiedEpisodes.length > 0 && expectedEps.length > 0
      ? expectedEps.filter((n) => !verifiedEpisodes.includes(n))
      : [],
  );

  const coveragePct = $derived(
    verifiedEpisodes.length > 0 && effectiveTotal
      ? Math.min(100, Math.round((verifiedEpisodes.length / effectiveTotal) * 100))
      : null,
  );

  const isComplete = $derived(
    verifiedEpisodes.length > 0 &&
      effectiveTotal !== null &&
      missingEpisodes.length === 0 &&
      verifiedEpisodes.length >= effectiveTotal,
  );

  const sizeBytes = $derived(Number(file.size ?? file.size_bytes ?? 0));
  const avgPerEp = $derived(
    sizeBytes > 0 && verifiedEpisodes.length > 0
      ? sizeBytes / verifiedEpisodes.length
      : sizeBytes > 0 && effectiveTotal
        ? sizeBytes / effectiveTotal
        : null,
  );

  const episodeRangeText = $derived.by(() => {
    if (verifiedEpisodes.length === 0) return 'Unverified episode list (resolved on grab)';
    const first = String(verifiedEpisodes[0]).padStart(2, '0');
    const last = String(verifiedEpisodes[verifiedEpisodes.length - 1]).padStart(2, '0');
    const range = verifiedEpisodes.length === 1 ? `E${first}` : `E${first}–E${last}`;
    return effectiveTotal
      ? `${range} (${verifiedEpisodes.length}/${effectiveTotal} eps)`
      : `${range} (${verifiedEpisodes.length} verified eps)`;
  });

  const providerLabel = $derived(
    isDebrid
      ? file.debrid_badge || `${file.debrid_provider || 'TorBox'} · Instant`
      : file.indexer || file.origin_indexer || file.extracted_indexer || 'Torrent',
  );

  const qualityLabel = $derived(
    file.verdict?.quality_rung || (summary.quality !== 'Unknown' ? summary.quality : 'SD'),
  );

  const tags = $derived.by(() => {
    const out = new Set<string>();
    for (const t of file.quality_tags ?? []) {
      if (/^(?:DV|HDR10?\+?|VietSub|VietDub|Remux|WEB-DL|BluRay)$/i.test(t)) out.add(t);
    }
    if (file.dolby_vision) out.add('DV');
    if (file.hdr && !out.has('HDR10+')) out.add('HDR');
    if (file.vietsub) out.add('VietSub');
    if (file.vietdub) out.add('VietDub');
    return [...out];
  });

  const titleSegments = $derived(
    (file.raw_title ?? file.name ?? 'Season Pack').split(/(?<=[._\-\s])/).filter(Boolean),
  );
  const seasonCode = $derived(`S${String(season).padStart(2, '0')}`);
</script>

<article class="pack-batch" class:is-debrid={isDebrid} class:is-rejected={isRejected}>
  <div class="pack-head">
    <div class="pack-badges">
      {#if isDebrid}
        <Badge tone="success" size="xs" mono>
          <Zap size={10} aria-hidden="true" /> DEBRID PACK
        </Badge>
      {:else}
        <Badge tone="warning" size="xs" mono>
          <Package size={10} aria-hidden="true" /> TORRENT PACK
        </Badge>
      {/if}
      <Badge tone="info" size="xs" mono>{seasonCode}</Badge>
      <Badge tone="neutral" size="xs" mono>{qualityLabel}</Badge>
      {#if isComplete}
        <Badge tone="success" size="xs">
          Complete · {verifiedEpisodes.length}/{effectiveTotal} eps
        </Badge>
      {:else if verifiedEpisodes.length > 0}
        <Badge tone="info" size="xs">
          {verifiedEpisodes.length}{effectiveTotal ? `/${effectiveTotal}` : ''} verified eps
        </Badge>
      {:else}
        <Badge tone="warning" size="xs">Unverified contents</Badge>
      {/if}
      {#each tags as tag (tag)}
        <Badge tone="neutral" size="xs" mono>{tag}</Badge>
      {/each}
    </div>
  </div>

  <div class="pack-title-row">
    {#if rank}<span class="pack-rank">#{rank}</span>{/if}
    <span class="pack-title" title={file.raw_title ?? file.name}>
      {#each titleSegments as seg, idx (`${idx}-${seg}`)}{seg}{#if idx < titleSegments.length - 1}<wbr
          />{/if}{/each}
    </span>
  </div>

  <div class="pack-coverage">
    <div class="coverage-track" aria-hidden="true">
      <div
        class="coverage-fill"
        class:complete={isComplete}
        style:width={`${coveragePct ?? 0}%`}
      ></div>
    </div>
    <span class="coverage-label" class:is-complete={isComplete} class:is-unverified={coveragePct === null}>
      {coveragePct === null ? 'Unverified' : `${coveragePct}%`}
    </span>
  </div>

  <div class="pack-telemetry">
    <span class="tel-item">
      <strong>{providerLabel}</strong>{#if !isDebrid && summary.health !== 'Unknown'}
        · {summary.health}{/if}
    </span>
    <span class="tel-sep">·</span>
    <span class="tel-item">{episodeRangeText}</span>
    <span class="tel-sep">·</span>
    <span class="tel-item">
      {sizeBytes > 0 ? formatResultSize(sizeBytes) : 'Size unknown'}{#if avgPerEp}
        · ~{formatResultSize(avgPerEp)}/ep{/if}
    </span>
  </div>

  {#if missingEpisodes.length > 0}
    <div class="missing-row">
      <span class="missing-label">Missing:</span>
      <div class="missing-tags">
        {#each missingEpisodes.slice(0, 10) as ep (ep)}
          <Badge tone="danger" size="xs" mono>E{String(ep).padStart(2, '0')}</Badge>
        {/each}
        {#if missingEpisodes.length > 10}
          <span class="missing-more">+{missingEpisodes.length - 10} more</span>
        {/if}
      </div>
    </div>
  {/if}

  <div class="pack-actions">
    <div class="pack-actions-left">
      {#if packFiles.length > 0}
        <button
          type="button"
          class="files-toggle cui-button u044-q"
          data-variant="ghost"
          id="{panelId}-trigger"
          aria-expanded={filesOpen}
          aria-controls={panelId}
          onclick={() => (filesOpen = !filesOpen)}
        >
          <span>{filesOpen ? 'Hide files' : `Files (${packFiles.length})`}</span>
          <span class="cui-disclosure-trigger-pm" aria-hidden="true"></span>
        </button>
      {/if}
      {#if onDetails}
        <Button size="sm" variant="ghost" onclick={() => onDetails?.(file)}>
          <Info size={14} aria-hidden="true" /> Details
        </Button>
      {/if}
    </div>

    {#if onGrabPack}
      {#if isRejected}
        <Button
          size="sm"
          variant="ghost"
          class="force-grab"
          disabled={isGrabbing}
          onclick={(event: MouseEvent) => onGrabPack?.(file, event)}
        >
          <TriangleAlert size={14} aria-hidden="true" /> Force grab pack
        </Button>
      {:else}
        <PrimaryButton
          size="sm"
          loading={isGrabbing}
          disabled={isGrabbing}
          onclick={(event: MouseEvent) => onGrabPack?.(file, event)}
        >
          <Package size={14} aria-hidden="true" /> Grab full pack
        </PrimaryButton>
      {/if}
    {/if}
  </div>

  {#if packFiles.length > 0}
    <Disclosure bodyOnly id={panelId} open={filesOpen}>
      <ul class="inner-files" role="region" aria-label="Pack inner files">
        {#each packFiles as pf, idx (`${pf.path}-${idx}`)}
          {@const epLabel = pf.episodes?.length
            ? `${seasonCode}E${String(pf.episodes[0]).padStart(2, '0')}${pf.episodes.length > 1 ? `–E${String(pf.episodes[pf.episodes.length - 1]).padStart(2, '0')}` : ''}`
            : 'FILE'}
          <li class="inner-file-row">
            <span class="inner-ep">{epLabel}</span>
            <span class="inner-name" title={pf.path}>{pf.name}</span>
            <span class="inner-size">{formatResultSize(pf.size_bytes)}</span>
            {#if onGrabFile && pf.episodes?.length === 1}
              <Button
                size="sm"
                variant="ghost"
                disabled={isGrabbing}
                onclick={(event: MouseEvent) =>
                  onGrabFile?.(
                    {
                      ...file,
                      name: pf.name,
                      raw_title: pf.path || pf.name,
                      size: pf.size_bytes,
                      file_idx: pf.file_id ?? undefined,
                      packageSelection: false,
                      coveredEpisodes: pf.episodes,
                      packFiles: [pf],
                      _episodeContext: {
                        season: pf.season ?? season,
                        episode: pf.episodes![0],
                      },
                    },
                    event,
                  )}>Grab</Button
              >
            {/if}
          </li>
        {/each}
      </ul>
    </Disclosure>
  {/if}
</article>

<style>
  .pack-batch {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 12px 12px 12px 14px;
    border-bottom: 1px solid var(--cui-line);
    box-shadow: inset 2px 0 color-mix(in srgb, var(--cui-warning) 65%, transparent);
    background: transparent;
    font-variant-numeric: tabular-nums;
  }
  .pack-batch:last-child {
    border-bottom: 0;
  }
  .pack-batch.is-debrid {
    box-shadow: inset 2px 0 var(--cui-primary);
  }
  .pack-batch.is-rejected {
    opacity: 0.88;
  }
  .pack-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }
  .pack-badges {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 5px 6px;
  }
  .pack-badges :global(.badge) {
    display: inline-flex;
    align-items: center;
    gap: 3px;
  }
  .pack-title-row {
    display: flex;
    align-items: baseline;
    gap: 6px;
    min-width: 0;
  }
  .pack-rank {
    color: var(--cui-primary);
    font-family: var(--cui-font-mono);
    font-size: 0.72rem;
    flex-shrink: 0;
  }
  .pack-title {
    color: var(--cui-text-primary);
    font-size: var(--cui-text-sm);
    font-weight: 700;
    line-height: 1.35;
    overflow-wrap: anywhere;
  }
  .pack-coverage {
    display: flex;
    align-items: center;
    gap: var(--cui-space-sm);
  }
  .coverage-track {
    flex: 1;
    height: 6px;
    border-radius: var(--cui-radius-full);
    background: var(--cui-surface-3);
    overflow: hidden;
  }
  .coverage-fill {
    height: 100%;
    border-radius: inherit;
    background: var(--cui-primary);
    transition: width var(--cui-duration-base) var(--cui-ease-out);
  }
  .coverage-fill.complete {
    background: var(--cui-success);
  }
  .coverage-label {
    min-width: 7ch;
    text-align: end;
    font: 600 0.72rem/1 var(--cui-font-mono);
    color: var(--cui-text-secondary);
  }
  .coverage-label.is-complete {
    color: var(--cui-success);
  }
  .coverage-label.is-unverified {
    color: var(--cui-warning);
  }
  .pack-telemetry {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 4px 6px;
    font-family: var(--cui-font-mono);
    font-size: 0.7rem;
    color: var(--cui-text-secondary);
  }
  .tel-item strong {
    color: var(--cui-text-primary);
    font-weight: 600;
  }
  .tel-sep {
    color: var(--cui-text-tertiary);
  }
  .missing-row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 5px 6px;
    font-size: var(--cui-text-xs);
  }
  .missing-label {
    color: var(--cui-danger);
    font-weight: 600;
  }
  .missing-tags {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
  }
  .missing-more {
    color: var(--cui-text-tertiary);
    font-family: var(--cui-font-mono);
    font-size: 0.68rem;
  }
  .pack-actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }
  .pack-actions-left {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 4px;
  }
  .pack-actions :global(.force-grab) {
    color: var(--cui-warning);
  }
  .files-toggle {
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    color: var(--cui-primary);
    min-height: 28px;
    padding-inline: 8px;
  }
  .inner-files {
    list-style: none;
    margin: 2px 0 0;
    padding: 4px 0 0;
    border-top: 1px solid var(--cui-line);
    display: grid;
    max-height: 260px;
    overflow-y: auto;
  }
  .inner-file-row {
    display: grid;
    grid-template-columns: auto minmax(0, 1fr) auto auto;
    align-items: center;
    gap: 8px 12px;
    padding: 4px 2px;
    border-bottom: 1px solid color-mix(in srgb, var(--cui-line) 60%, transparent);
    font-family: var(--cui-font-mono);
    font-size: 0.7rem;
  }
  .inner-file-row:last-child {
    border-bottom: 0;
  }
  .inner-ep {
    color: var(--cui-primary);
    font-weight: 700;
    white-space: nowrap;
  }
  .inner-name {
    color: var(--cui-text-primary);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    min-width: 0;
  }
  .inner-size {
    color: var(--cui-text-secondary);
    white-space: nowrap;
    text-align: right;
  }
  @media (max-width: 640px) {
    .pack-actions {
      flex-direction: column;
      align-items: stretch;
    }
    .pack-actions-left {
      justify-content: flex-start;
    }
    .pack-actions :global(button) {
      width: 100%;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .coverage-fill {
      transition: none;
    }
  }
</style>
