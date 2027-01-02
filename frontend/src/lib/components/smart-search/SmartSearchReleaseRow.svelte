<!-- Lucian UX/UI Prompt #044 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#044 -->
<script lang="ts">
  import { Disclosure } from '@media-set/core-ui';
  import { Download, Info, Package, TriangleAlert, Zap } from 'lucide-svelte';
  import { Badge, Button, sourceBadge } from '@media-set/core-ui';
  import {
    classifyDeliveryTier,
    formatResultSize,
    isSingleFileRelease,
    releaseSummary,
    releaseTags,
    resultSource,
    summarizeVerdict,
    type RawSearchResult,
  } from './resultUtils';

  interface Props {
    file: RawSearchResult;
    rank?: number;
    recommend?: boolean;
    onDownload?: (file: RawSearchResult, event: MouseEvent) => void;
    onDetails?: (file: RawSearchResult) => void;
  }

  let { file, rank, recommend = true, onDownload, onDetails }: Props = $props();

  const panelId = $props.id();
  const contentsPanelId = `${panelId}-contents`;
  let breakdownOpen = $state(false);
  let contentsOpen = $state(false);

  const summary = $derived(releaseSummary(file));
  const isPack = $derived(file.packageSelection === true);
  const packFiles = $derived(isPack ? (file.packFiles ?? []) : []);
  const verifiedEpisodeCount = $derived(
    new Set(packFiles.flatMap((pf) => pf.episodes ?? []).filter((n) => Number.isInteger(n) && n > 0))
      .size,
  );
  // Enable direct grabbing for both single files and season packs that have a grab identity.
  const canDownload = $derived(
    Boolean(onDownload) &&
      Boolean(file.download_ref || file.url || file.info_hash || isSingleFileRelease(file)),
  );
  const verdict = $derived(file.verdict ?? null);
  const delivery = $derived(classifyDeliveryTier(file, verdict));
  const verdictSummary = $derived(summarizeVerdict(file, verdict, recommend ? rank : undefined));
  const isRejected = $derived(verdict !== null && !verdict.accepted);
  const fullReleaseTitle = $derived(file.raw_title ?? file.name ?? 'Unnamed release');

  const sourceKind = $derived(resultSource(file));
  const isCached = $derived(
    file.cached === true ||
      file.availability === 'cached' ||
      file.debrid_cache_state === 'instant',
  );
  const sourceMeta = $derived.by(() => {
    const badgeKey =
      sourceKind === 'stream'
        ? file.delivery_kind === 'hls_stream'
          ? 'hls_stream'
          : 'stream'
        : sourceKind;
    const spec = sourceBadge(badgeKey, { instant: isCached && sourceKind !== 'fshare' });
    return {
      label: spec.label,
      tone: spec.tone,
      instant: isCached && (sourceKind === 'debrid' || sourceKind === 'torbox'),
    };
  });

  // Split filename tokens after dots/underscores/hyphens so long scene names wrap at token
  // boundaries instead of breaking a word like "WEB-DL" into "W / EB-DL".
  const filenameSegments = $derived.by(() => {
    const raw = file.name ?? 'Unnamed release';
    return raw.split(/(?<=[._\-\s])/).filter((seg) => seg.length > 0);
  });

  const languageTags = $derived([...releaseTags(file)].filter((tag) => tag.startsWith('VIE.')));

  const displayQuality = $derived(
    verdictSummary?.qualityLabel && summary.quality === 'Unknown'
      ? verdictSummary.qualityLabel
      : summary.quality,
  );
</script>

{#snippet sourceInfo()}
  <div class="release-source-col">
    <span class="source-chip">
      <Badge tone={sourceMeta.tone} size="xs" mono>
        {#if sourceMeta.instant}<Zap size={10} aria-hidden="true" />{/if}{sourceMeta.label}
      </Badge>
    </span>
    <span class="signal-sub">{summary.health !== 'Unknown' ? summary.health : summary.fit}</span>
  </div>
{/snippet}

{#snippet qualityInfo()}
  <div class="release-quality-col">
    <span class="quality-val">{displayQuality}</span>
    <span class="size-val">{summary.size}</span>
  </div>
{/snippet}

<tr class="release-row" class:is-rejected={isRejected}>
  <td class="release-main">
    <div class="release-heading">
      {#if rank}<span class="rank">#{rank}</span>{/if}
      <span class="filename" title={file.name}>
        {#each filenameSegments as seg, idx (`${idx}-${seg}`)}{seg}{#if idx < filenameSegments.length - 1}<wbr
            />{/if}{/each}
      </span>
    </div>

    <div class="verdict-strip" aria-label="Release verdict">
      {#each languageTags as tag (tag)}
        <Badge size="xs" tone="info" mono>{tag}</Badge>
      {/each}
      {#if isPack}
        <Badge tone="warning" size="xs" mono>PACK</Badge>
        {#if packFiles.length > 0}
          <Badge tone="success" size="xs" mono>
            {verifiedEpisodeCount > 0
              ? `${verifiedEpisodeCount} EP VERIFIED`
              : `${packFiles.length} FILES`}
          </Badge>
          <button
            type="button"
            class="why-btn u044-q cui-button"
            data-variant="ghost"
            id="{contentsPanelId}-trigger"
            aria-expanded={contentsOpen}
            aria-controls={contentsPanelId}
            onclick={() => (contentsOpen = !contentsOpen)}
          >
            <span>{contentsOpen ? 'Hide contents' : `Contents (${packFiles.length})`}</span>
            <span class="cui-disclosure-trigger-pm" aria-hidden="true"></span>
          </button>
        {/if}
      {/if}
      {#if verdictSummary}
        <span
          class="verdict-pill"
          class:recommended={verdictSummary.kind === 'recommended'}
          class:upgrade={verdictSummary.kind === 'upgrade'}
          class:eligible={verdictSummary.kind === 'eligible'}
          class:rejected={verdictSummary.kind === 'rejected'}
        >
          {verdictSummary.pillText}
        </span>

        {#if isRejected && verdictSummary.primaryReason}
          <span class="reason-rejected">{verdictSummary.primaryReason}</span>
        {/if}

        {#if verdictSummary.hasBreakdown}
          <button
            type="button"
            class="why-btn u044-q cui-button"
            data-variant="ghost"
            id="{panelId}-trigger"
            aria-expanded={breakdownOpen}
            aria-controls={panelId}
            onclick={() => (breakdownOpen = !breakdownOpen)}
          >
            <span>{breakdownOpen ? 'Hide why' : 'Why?'}</span>
            <span class="cui-disclosure-trigger-pm" aria-hidden="true"></span>
          </button>
        {/if}
      {/if}
    </div>
    <div class="mobile-meta">{@render sourceInfo()} {@render qualityInfo()}</div>
  </td>

  <td class="release-meta-cell">{@render sourceInfo()}</td>
  <td class="release-meta-cell">{@render qualityInfo()}</td>

  <td><div class="actions">
    <Button
      size="sm"
      variant="ghost"
      aria-label={`Details for ${file.name ?? 'release'}`}
      onclick={() => onDetails?.(file)}><Info size={15} aria-hidden="true" /> <span>Details</span></Button
    >
    {#if canDownload}
      {#if isRejected}
        <Button
          size="sm"
          variant="ghost"
          class="force-grab"
          aria-label="Force grab"
          title="Overrides the quality profile rejection and downloads this release anyway"
          onclick={(event: MouseEvent) => onDownload?.(file, event)}
          ><TriangleAlert size={15} aria-hidden="true" /> <span>Force grab</span></Button
        >
      {:else if isPack}
        <Button
          size="sm"
          variant="primary"
          aria-label="Grab pack"
          title="Queue this full season pack directly"
          onclick={(event: MouseEvent) => onDownload?.(file, event)}
          ><Package size={15} aria-hidden="true" /> <span>Grab pack</span></Button
        >
      {:else}
        <Button
          size="sm"
          variant="primary"
          aria-label="Grab"
          onclick={(event: MouseEvent) => onDownload?.(file, event)}
          ><Download size={15} aria-hidden="true" /> <span>Grab</span></Button>
        >
      {/if}
    {/if}
  </div></td>
</tr>

{#if verdictSummary?.hasBreakdown || packFiles.length > 0}
  <tr class="release-details" hidden={!breakdownOpen && !contentsOpen}><td colspan="4">
  {#if verdictSummary?.hasBreakdown}
    <div class="breakdown-wrap">
      <Disclosure bodyOnly id={panelId} open={breakdownOpen}>
        <div class="breakdown-panel" role="region" aria-label="Release score breakdown">
          <div class="breakdown-header">
            <div class="breakdown-meta">
              <span class="meta-chip">
                Quality: <strong>{verdictSummary.qualityLabel || displayQuality}</strong>
              </span>
              <span class="meta-chip">
                Delivery: <strong>{delivery.badge}</strong>
              </span>
              <span class="meta-chip">
                Total score: <strong>{verdictSummary.scoreText}</strong>
              </span>
            </div>
            <span class="delivery-hint">{delivery.hint}</span>
          </div>

          <div class="full-release-name" aria-label="Full release filename">
            {fullReleaseTitle}
          </div>

          {#if verdictSummary.allTraits.length > 0}
            <div class="breakdown-section">
              <span class="section-heading">Quality &amp; custom-format points</span>
              <div class="points-grid">
                {#each verdictSummary.allTraits as trait (`bd-${trait.rawLabel}-${trait.points}`)}
                  <div class="point-item" class:is-neg={trait.points < 0}>
                    <span class="point-label">{trait.label}</span>
                    <strong class="point-val">{trait.formattedPoints} pts</strong>
                  </div>
                {/each}
              </div>
            </div>
          {/if}

          {#if verdictSummary.rejections.length > 0}
            <div class="breakdown-section rejection-section">
              <span class="section-heading">Why the profile rejected this release</span>
              <ul class="rejection-list">
                {#each verdictSummary.rejections as reason (reason)}
                  <li>{reason}</li>
                {/each}
              </ul>
              {#if canDownload}
                <p class="override-note">
                  Need this specific copy? Select <strong>Force grab</strong> to override your Quality
                  Profile for this download.
                </p>
              {/if}
            </div>
          {/if}
        </div>
      </Disclosure>
    </div>
  {/if}

  {#if packFiles.length > 0}
    <div class="breakdown-wrap">
      <Disclosure bodyOnly id={contentsPanelId} open={contentsOpen}>
        <div class="contents-panel" role="region" aria-label="Verified pack contents">
          <div class="contents-header">
            <span class="section-heading">
              Verified inner files ({packFiles.length})
            </span>
          </div>
          <ul class="contents-list">
            {#each packFiles as pf, idx (`${pf.path}-${idx}`)}
              {@const epLabel = pf.episodes?.length
                ? `S${String(pf.season ?? 0).padStart(2, '0')}E${String(pf.episodes[0]).padStart(2, '0')}${pf.episodes.length > 1 ? `–E${String(pf.episodes[pf.episodes.length - 1]).padStart(2, '0')}` : ''}`
                : 'FILE'}
              <li class="contents-row">
                <span class="contents-ep">{epLabel}</span>
                <span class="contents-name" title={pf.path}>{pf.name}</span>
                <span class="contents-size">{formatResultSize(pf.size_bytes)}</span>
                {#if canDownload && pf.episodes?.length === 1 && pf.season != null}
                  <Button
                    size="sm"
                    variant="ghost"
                    onclick={(event: MouseEvent) =>
                      onDownload?.(
                        {
                          ...file,
                          name: pf.name,
                          raw_title: pf.path || pf.name,
                          size: pf.size_bytes,
                          file_idx: pf.file_id ?? undefined,
                          packageSelection: false,
                          coveredEpisodes: pf.episodes,
                          packFiles: [pf],
                          _grabTarget: {
                            kind: 'episode',
                            season: pf.season!,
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
        </div>
      </Disclosure>
    </div>
  {/if}
  </td></tr>
{/if}

<style>
  .release-row {
    color: var(--cui-text-secondary);
    font-size: var(--cui-text-xs);
    line-height: 1.4;
    font-variant-numeric: tabular-nums;
    transition: background-color var(--cui-duration-fast) var(--cui-ease-out);
  }
  .release-row td {
    padding: var(--release-cell-pad, 8px);
    border-bottom: 1px solid var(--cui-line);
    vertical-align: middle;
  }
  .release-details td { padding: 0 var(--release-cell-pad, 8px); }
  .release-row.is-rejected {
    opacity: 0.88;
  }
  @media (hover: hover) {
    .release-row:hover {
      background: var(--cui-surface-hover);
    }
  }
  .release-main {
    min-width: 0;
    overflow-wrap: anywhere;
  }
  .verdict-strip { margin-top: 4px; }
  .release-heading,
  .actions,
  .verdict-strip,
  .breakdown-meta,
  .point-item {
    display: flex;
    align-items: center;
    gap: var(--cui-space-xs);
  }
  .release-heading {
    align-items: baseline;
    color: var(--cui-text-primary);
    font-size: var(--cui-text-sm);
    font-weight: 600;
    line-height: 1.35;
  }
  .rank {
    color: var(--cui-primary);
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    font-size: 0.72rem;
    min-width: 2.3ch;
    flex-shrink: 0;
  }
  .filename {
    min-width: 0;
  }
  .release-source-col,
  .release-quality-col {
    display: flex;
    flex-direction: column;
    gap: 3px;
    min-width: 0;
  }
  .release-quality-col {
    text-align: right;
    align-items: flex-end;
  }
  .source-chip :global(.badge) {
    display: inline-flex;
    align-items: center;
    gap: 3px;
  }
  .signal-sub {
    font-family: var(--cui-font-mono);
    font-size: 0.68rem;
    color: var(--cui-text-secondary);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .quality-val {
    font-family: var(--cui-font-mono);
    font-size: 0.72rem;
    font-weight: 700;
    color: var(--cui-text-primary);
    overflow-wrap: anywhere;
  }
  .size-val {
    font-family: var(--cui-font-mono);
    font-size: 0.68rem;
    color: var(--cui-text-secondary);
    white-space: nowrap;
  }
  .actions :global(.force-grab) {
    color: var(--cui-warning);
  }
  .actions {
    flex-shrink: 0;
    justify-content: flex-end;
  }
  .verdict-strip,
  .breakdown-meta {
    flex-wrap: wrap;
    gap: 4px 10px;
  }
  .verdict-pill {
    font-weight: 600;
  }
  .recommended,
  .eligible,
  .point-val {
    color: var(--cui-secondary);
  }
  .upgrade {
    color: var(--cui-primary);
  }
  .rejected,
  .reason-rejected,
  .is-neg .point-val,
  .rejection-section .section-heading {
    color: color-mix(in srgb, var(--cui-danger) 82%, var(--cui-text-primary));
  }
  .why-btn {
    color: var(--cui-primary);
    font-size: var(--cui-text-xs);
    min-height: 24px;
    padding-inline: 6px;
  }
  .breakdown-wrap {
    min-width: 0;
  }
  .meta-chip strong,
  .section-heading,
  .rejection-list {
    color: var(--cui-text-primary);
  }
  .breakdown-panel {
    display: grid;
    gap: var(--cui-space-sm);
    padding-top: var(--cui-space-sm);
    border-top: 1px solid var(--cui-line, var(--cui-glass-border));
  }
  .full-release-name {
    font-family: var(--cui-font-mono);
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }
  .section-heading {
    font-weight: 600;
  }
  .points-grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(min(100%, 15rem), 1fr));
    gap: 0 var(--cui-space-lg);
  }
  .point-item {
    justify-content: space-between;
    padding-block: 4px;
    border-bottom: 1px solid var(--cui-line, var(--cui-glass-border));
  }
  .point-val {
    flex-shrink: 0;
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
  }
  .rejection-list {
    padding-inline-start: 1rem;
    margin-block: 4px;
  }
  .override-note {
    margin: 0;
  }
  .override-note strong {
    color: var(--cui-warning);
  }
  .contents-panel {
    display: grid;
    gap: 6px;
    padding-top: var(--cui-space-sm);
    border-top: 1px solid var(--cui-line, var(--cui-glass-border));
  }
  .contents-header {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }
  .contents-list {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    max-height: 280px;
    overflow-y: auto;
  }
  .contents-row {
    display: grid;
    grid-template-columns: auto minmax(0, 1fr) auto auto;
    align-items: center;
    gap: 8px 12px;
    padding: 4px 2px;
    border-bottom: 1px solid color-mix(in srgb, var(--cui-line) 65%, transparent);
    font-family: var(--cui-font-mono);
    font-size: 0.7rem;
    font-variant-numeric: tabular-nums;
  }
  .contents-row:last-child {
    border-bottom: 0;
  }
  .contents-ep {
    color: var(--cui-primary);
    font-weight: 700;
    white-space: nowrap;
  }
  .contents-name {
    color: var(--cui-text-primary);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    min-width: 0;
  }
  .contents-size {
    color: var(--cui-text-secondary);
    white-space: nowrap;
    text-align: right;
  }
  .mobile-meta { display: none; }
  @media (max-width: 720px) {
    .release-row .release-meta-cell { display: none; }
    .mobile-meta,
    .mobile-meta .release-source-col,
    .mobile-meta .release-quality-col {
      display: flex;
      flex-flow: row wrap;
      align-items: center;
      text-align: start;
      gap: 4px 6px;
    }
    .mobile-meta { margin-top: 4px; }
    .actions { flex-wrap: wrap; }
    .actions :global(button) {
      min-width: var(--cui-touch-min, 44px);
      min-height: var(--cui-touch-min, 44px);
      padding-inline: 0;
    }
    .actions span {
      position: absolute;
      width: 1px;
      height: 1px;
      overflow: hidden;
      clip-path: inset(50%);
    }
    .release-heading { display: block; }
    .rank { margin-inline-end: 4px; }
    .signal-sub { white-space: normal; overflow-wrap: anywhere; }
    .size-val { white-space: normal; }
  }
  @media (pointer: coarse), (max-width: 720px) {
    .why-btn {
      min-height: var(--cui-touch-min);
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .release-row {
      transition: none;
    }
  }
</style>
