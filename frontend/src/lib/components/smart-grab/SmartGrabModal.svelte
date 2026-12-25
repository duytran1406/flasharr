<script lang="ts">
  import { CheckCheck, Download, Layers, Package, Server, Sparkles, TriangleAlert, Video, Zap } from 'lucide-svelte';
  import { Badge, Modal, PrimaryButton } from '@media-set/core-ui';
  import { smartGrabStore } from '$lib/stores/smartGrab';
  import { downloadStore } from '$lib/stores/downloads.svelte';
  import { toasts } from '$lib/stores/toasts';
  import { post } from '$lib/api/client';
  import type { GrabResponse } from '$lib/api/generated/GrabResponse';
  import { formatResultSize } from '../smart-search/resultUtils';
  import SmartGrabHeader from './SmartGrabHeader.svelte';
  import SmartGrabSetCard from './SmartGrabSetCard.svelte';
  import {
    buildSmartGrabPlan,
    collectSeasonPackCandidates,
    uniqueGrabFiles,
    type QuickGrabScenario,
    type SmartGrabFile,
    type SmartGrabPackCandidate,
    type SmartGrabPlan,
    type SmartGrabSet,
  } from './smartGrabUtils';

  type GrabTab = 'recommended' | 'packs' | 'quality' | 'source';

  const emptyPlan: SmartGrabPlan = {
    quickGrabScenarios: [],
    qualitySets: [],
    releaseGroupSets: [],
    patternSets: [],
    quickGrabInfo: { count: 0, avgSize: 0, files: [] },
    totalAvailableEpisodes: 0,
    allExpectedEpisodes: [],
    tmdbEpisodeCount: 0,
    airedEpisodes: 0,
    ownedCount: 0,
    downloadedCount: 0,
    coverageKnown: false,
  };

  let activeTab = $state<GrabTab>('recommended');
  /** Expanded file list: a set id, or "quick-grab" for the recommended card. */
  let expandedSetId = $state<string | null>(null);
  let isGrabbing = $state(false);
  let skipDownloaded = $state(true);

  const plan = $derived.by(() => {
    const data = $smartGrabStore.data;
    return data?.seasons
      ? buildSmartGrabPlan(data.seasons, {
          skipDownloaded,
          existingDownloads: data.existingDownloads,
          targetSeason: data.targetSeason,
          tmdbSeasonEpisodeCounts: data.tmdbSeasonEpisodeCounts,
        })
      : emptyPlan;
  });

  const packCandidates = $derived.by(() => {
    const data = $smartGrabStore.data;
    return data?.seasons
      ? collectSeasonPackCandidates(data.seasons, data.targetSeason)
      : [];
  });

  const balanced = $derived(
    plan.quickGrabScenarios.find((scenario) => scenario.kind === 'balanced'),
  );
  const alternatives = $derived(
    plan.quickGrabScenarios.filter(
      (scenario) => scenario.kind !== 'balanced' && scenario.kind !== 'same_source',
    ),
  );
  const balancedFiles = $derived(balanced?.files ?? plan.quickGrabInfo.files);
  const balancedSizes = $derived(
    uniqueGrabFiles(balancedFiles)
      .map((entry) => entry.file.size ?? 0)
      .filter((size) => size > 0),
  );
  const balancedSet = $derived<SmartGrabSet>({
    id: balanced?.id ?? 'balanced',
    name: 'Balanced',
    episodeCount: balancedFiles.length,
    totalEpisodes: plan.totalAvailableEpisodes,
    coverage:
      balanced?.coverage ??
      (plan.totalAvailableEpisodes
        ? (plan.quickGrabInfo.count / plan.totalAvailableEpisodes) * 100
        : 0),
    avgSize: balancedSizes.length
      ? balancedSizes.reduce((sum, size) => sum + size, 0) / balancedSizes.length
      : 0,
    missingEpisodes: balanced?.missingEpisodes ?? [],
    coverageKnown: plan.coverageKnown,
    files: balancedFiles,
  });

  const hasRecommended = $derived(
    plan.quickGrabScenarios.length > 0 || plan.quickGrabInfo.count > 0,
  );
  const hasOptions = $derived(
    hasRecommended ||
      packCandidates.length > 0 ||
      plan.qualitySets.length > 0 ||
      plan.releaseGroupSets.length > 0 ||
      plan.patternSets.length > 0,
  );

  /** Same-source scenarios presented as sets for the BY SOURCE section. */
  const sourceSets = $derived(
    plan.quickGrabScenarios
      .filter((scenario) => scenario.kind === 'same_source')
      .map((scenario) => ({
        id: scenario.id,
        name: scenario.name.replace('Same Source · ', ''),
        episodeCount: scenario.files.length,
        totalEpisodes: plan.totalAvailableEpisodes,
        coverage: scenario.coverage,
        avgSize: 0,
        missingEpisodes: scenario.missingEpisodes,
        coverageKnown: scenario.coverageKnown,
        files: scenario.files,
      })),
  );

  const scenarioSet = (scenario: QuickGrabScenario): SmartGrabSet => ({
    id: scenario.id,
    name: scenario.name,
    episodeCount: scenario.files.length,
    totalEpisodes: plan.totalAvailableEpisodes,
    coverage: scenario.coverage,
    avgSize: 0,
    missingEpisodes: scenario.missingEpisodes,
    coverageKnown: scenario.coverageKnown,
    files: scenario.files,
  });

  let lastOpenKey = '';
  $effect(() => {
    const data = $smartGrabStore.data;
    const isOpen = $smartGrabStore.isOpen;
    if (!isOpen || !data) {
      lastOpenKey = '';
      return;
    }
    const key = `${data.tmdbId}:${data.targetSeason ?? ''}:${data.searchSessionId ?? ''}`;
    if (key === lastOpenKey) return;
    lastOpenKey = key;
    expandedSetId = null;
    activeTab = hasRecommended
      ? 'recommended'
      : packCandidates.length > 0
        ? 'packs'
        : plan.qualitySets.length > 0
          ? 'quality'
          : 'source';
  });

  /** Queue each distinct whole release once, three requests at a time. */
  async function grabFiles(files: SmartGrabFile[], fallbackCount: number) {
    const data = $smartGrabStore.data;
    if (!data || files.length === 0 || isGrabbing) return;
    const acquisitions = uniqueGrabFiles(files);
    isGrabbing = true;
    try {
      const concurrency = 3;
      let queued = 0;
      let failed = 0;
      let firstError: string | undefined;
      const tvdbNum = data.tvdbId != null ? Number(data.tvdbId) : NaN;
      const tmdbNum = data.tmdbId ? Number(data.tmdbId) : NaN;
      const batchId =
        Number.isFinite(tvdbNum) && tvdbNum > 0
          ? `media:tv:${Math.trunc(tvdbNum)}`
          : Number.isFinite(tmdbNum) && tmdbNum > 0
            ? `media:tv-tmdb:${Math.trunc(tmdbNum)}`
            : `batch:${Date.now()}`;
      const batchName = data.title?.trim() || 'TV Series';

      for (let start = 0; start < acquisitions.length; start += concurrency) {
        const chunk = acquisitions.slice(start, start + concurrency);
        const responses = await Promise.all(
          chunk.map(async (entry) => {
            const candidate = entry.file.download_ref ?? entry.file.downloadRef;
            const rawUrl = entry.file.url;
            if (entry.file.verdict?.accepted === false)
              return { ok: false, msg: 'Release was rejected' };
            if (!candidate && !rawUrl) return { ok: false, msg: 'No download_ref or url' };
            if (candidate && !candidate.includes('://') && !data.searchSessionId) {
              return { ok: false, msg: 'Search session expired. Search again before grabbing.' };
            }
            try {
              if (candidate && data.searchSessionId && !candidate.includes('://')) {
                await post<GrabResponse>(
                  `/api/searches/${encodeURIComponent(data.searchSessionId)}/grab`,
                  {
                    candidate,
                    batch_id: batchId,
                    batch_name: batchName,
                  },
                );
                return { ok: true };
              }
              const res = await downloadStore.addDownload(
                {
                  url: rawUrl ?? candidate ?? '',
                  batch_id: batchId,
                  batch_name: batchName,
                  tmdb: {
                    tmdb_id: Number.isFinite(tmdbNum) && tmdbNum > 0 ? tmdbNum : null,
                    tvdb_id: Number.isFinite(tvdbNum) && tvdbNum > 0 ? tvdbNum : null,
                    media_type: 'tv',
                    title: batchName,
                    year: data.year ?? null,
                    season: entry.seasonNum,
                    episode: entry.epNum,
                  },
                },
                { notify: false },
              );
              return res.success ? { ok: true } : { ok: false, msg: res.error };
            } catch (err) {
              const msg = err instanceof Error ? err.message : String(err);
              return { ok: false, msg };
            }
          }),
        );
        for (const res of responses) {
          if (res.ok) queued += 1;
          else {
            failed += 1;
            if (!firstError) firstError = res.msg;
          }
        }
      }

      if (failed > 0) {
        const summary =
          queued > 0
            ? `Smart Grab partially failed: queued ${queued}/${acquisitions.length} releases.`
            : 'Smart Grab failed.';
        toasts.error(firstError ? `${summary} ${firstError}` : summary);
        return;
      }

      const message =
        fallbackCount === 0
          ? `Smart Grab: ${files.length} episodes queued in ${acquisitions.length} releases.`
          : `Smart Grab: ${files.length} episodes (${files.length - fallbackCount} direct + ${fallbackCount} fallback) in ${acquisitions.length} releases.`;
      toasts.success(message);
      void downloadStore.fetchBatches();
      smartGrabStore.close();
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      toasts.error(`Smart Grab failed: ${msg}`);
    } finally {
      isGrabbing = false;
    }
  }

  async function grabPackCandidate(pack: SmartGrabPackCandidate) {
    const data = $smartGrabStore.data;
    if (!data || isGrabbing) return;
    isGrabbing = true;
    try {
      const candidate = pack.file.download_ref ?? pack.file.downloadRef;
      const tvdbNum = data.tvdbId != null ? Number(data.tvdbId) : NaN;
      const tmdbNum = data.tmdbId ? Number(data.tmdbId) : NaN;
      const batchId =
        Number.isFinite(tvdbNum) && tvdbNum > 0
          ? `media:tv:${Math.trunc(tvdbNum)}`
          : Number.isFinite(tmdbNum) && tmdbNum > 0
            ? `media:tv-tmdb:${Math.trunc(tmdbNum)}`
            : `batch:${Date.now()}`;
      const batchName = data.title?.trim() || 'TV Series';

      if (candidate && data.searchSessionId && !candidate.includes('://')) {
        await post<GrabResponse>(
          `/api/searches/${encodeURIComponent(data.searchSessionId)}/grab`,
          { candidate, batch_id: batchId, batch_name: batchName },
        );
      } else if (pack.file.url || candidate) {
        const res = await downloadStore.addDownload(
          {
            url: pack.file.url ?? candidate ?? '',
            batch_id: batchId,
            batch_name: batchName,
            tmdb: {
              tmdb_id: Number.isFinite(tmdbNum) && tmdbNum > 0 ? tmdbNum : null,
              tvdb_id: Number.isFinite(tvdbNum) && tvdbNum > 0 ? tvdbNum : null,
              media_type: 'tv',
              title: batchName,
              year: data.year ?? null,
              season: pack.season,
            },
          },
          { notify: false },
        );
        if (!res.success) throw new Error(res.error || 'Failed to queue season pack');
      } else {
        throw new Error('No download reference for this season pack');
      }

      toasts.success(`Season ${pack.season} pack queued.`);
      void downloadStore.fetchBatches();
      smartGrabStore.close();
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      toasts.error(`Season pack grab failed: ${msg}`);
    } finally {
      isGrabbing = false;
    }
  }

  async function grabSet(set: SmartGrabSet) {
    const files = [...set.files];
    const fallbackCount = set.files.filter((entry) => entry.isFallback).length;
    await grabFiles(files, fallbackCount);
  }

  async function grabQuick() {
    await grabFiles(plan.quickGrabInfo.files, 0);
  }

  async function grabScenario(files: SmartGrabFile[]) {
    await grabFiles(files, 0);
  }

  function handleBackToSearch() {
    const back = $smartGrabStore.data?.onBackToSearch;
    smartGrabStore.close();
    back?.();
  }

  const toggleSet = (id: string) => (expandedSetId = expandedSetId === id ? null : id);
</script>

<Modal
  open={$smartGrabStore.isOpen && !!$smartGrabStore.data}
  onClose={() => smartGrabStore.close()}
  maxWidth="920px"
  maxHeight="86dvh"
  surface="flat"
  accent="var(--cui-primary)"
  ariaLabel="Smart Grab"
>
  {#snippet header()}
    <SmartGrabHeader
      title={$smartGrabStore.data?.title || 'Smart Grab'}
      downloadedCount={plan.ownedCount}
      {skipDownloaded}
      disabled={isGrabbing}
      onSkipToggle={(skip) => (skipDownloaded = skip)}
      onBack={$smartGrabStore.data?.onBackToSearch ? handleBackToSearch : undefined}
      onClose={() => smartGrabStore.close()}
    />
  {/snippet}

  {#if $smartGrabStore.isOpen && $smartGrabStore.data}
    {#if !hasOptions}
      <div class="empty-state" role="status" aria-live="polite">
        <CheckCheck size={32} color="var(--cui-secondary)" aria-hidden="true" />
        <p>No eligible episodes to queue.</p>
        <span>Everything is already downloaded or no matching files remain.</span>
      </div>
    {:else}
      <div class="sg-tabs" role="tablist" aria-label="Season plan views">
        <button
          type="button"
          role="tab"
          aria-selected={activeTab === 'recommended'}
          class="sg-tab"
          onclick={() => (activeTab = 'recommended')}
        >
          <Sparkles size={14} aria-hidden="true" />
          <span>Recommended</span>
          {#if hasRecommended}
            <strong class="tab-count">{balancedSet.episodeCount}/{plan.totalAvailableEpisodes}</strong>
          {/if}
        </button>

        <button
          type="button"
          role="tab"
          aria-selected={activeTab === 'packs'}
          class="sg-tab"
          onclick={() => (activeTab = 'packs')}
        >
          <Package size={14} aria-hidden="true" />
          <span>Season Packs</span>
          <strong class="tab-count">{packCandidates.length}</strong>
        </button>

        <button
          type="button"
          role="tab"
          aria-selected={activeTab === 'quality'}
          class="sg-tab"
          onclick={() => (activeTab = 'quality')}
        >
          <Video size={14} aria-hidden="true" />
          <span>By Quality</span>
          <strong class="tab-count">{plan.qualitySets.length}</strong>
        </button>

        <button
          type="button"
          role="tab"
          aria-selected={activeTab === 'source'}
          class="sg-tab"
          onclick={() => (activeTab = 'source')}
        >
          <Server size={14} aria-hidden="true" />
          <span>By Source &amp; Group</span>
          <strong class="tab-count">{sourceSets.length + plan.releaseGroupSets.length}</strong>
        </button>
      </div>

      <div class="sg-panel" role="tabpanel">
        {#if activeTab === 'recommended'}
          {#if !hasRecommended}
            <div class="panel-empty">
              <p>No episode-level plan is available yet.</p>
              {#if packCandidates.length > 0}
                <span>
                  {packCandidates.length} season pack{packCandidates.length === 1 ? '' : 's'} found
                  with unverified episode contents. Open the <strong>Season Packs</strong> tab to grab
                  directly.
                </span>
              {/if}
            </div>
          {:else}
            <SmartGrabSetCard
              set={balancedSet}
              quick
              expanded={expandedSetId === 'quick-grab'}
              {isGrabbing}
              downloadedCount={plan.downloadedCount}
              badgeVariant="smart"
              primaryBadgeText="Recommended"
              onToggleFiles={() => toggleSet('quick-grab')}
              onGrab={() => (balanced ? grabScenario(balanced.files) : grabQuick())}
            />
            {#if balanced}
              <div class="facts" aria-label="Balanced plan summary">
                <span>{balanced.sourceCount} source{balanced.sourceCount === 1 ? '' : 's'}</span>
                <span>
                  {balanced.acquisitionCount} acquisition{balanced.acquisitionCount === 1 ? '' : 's'}
                </span>
                {#each balanced.warnings as warning (warning)}
                  <span class="warning">{warning}</span>
                {/each}
              </div>
            {/if}
            {#if alternatives.length > 0}
              <h3 class="sub-heading">Alternative plans</h3>
              {#each alternatives as scenario (scenario.id)}
                <SmartGrabSetCard
                  set={scenarioSet(scenario)}
                  expanded={expandedSetId === scenario.id}
                  {isGrabbing}
                  downloadedCount={plan.downloadedCount}
                  badgeVariant="source"
                  primaryBadgeText={scenario.kind.replaceAll('_', ' ')}
                  onToggleFiles={() => toggleSet(scenario.id)}
                  onGrab={() => grabScenario(scenario.files)}
                />
              {/each}
            {/if}
          {/if}
        {:else if activeTab === 'packs'}
          {#if packCandidates.length === 0}
            <div class="panel-empty">No season packs found for this search.</div>
          {:else}
            <p class="pack-caution">
              <TriangleAlert size={14} aria-hidden="true" />
              Unverified pack titles are excluded from episode % coverage. You can still grab a pack
              directly below.
            </p>
            <div class="pack-list">
              {#each packCandidates as pack (pack.id)}
                <div class="pack-row">
                  <div class="pack-info">
                    <div class="pack-badges">
                      <Badge tone="warning" size="xs" mono>
                        S{String(pack.season).padStart(2, '0')} PACK
                      </Badge>
                      <Badge
                        tone={pack.cached ? 'success' : pack.source === 'fshare' ? 'primary' : 'neutral'}
                        size="xs"
                        mono
                      >
                        {#if pack.cached}<Zap size={10} aria-hidden="true" />TB INSTANT{:else}{pack.source.toUpperCase()}{/if}
                      </Badge>
                      <Badge tone="info" size="xs" mono>{pack.quality}</Badge>
                      {#if pack.verifiedEpisodeCount > 0}
                        <Badge tone="success" size="xs" mono>
                          {pack.verifiedEpisodeCount} verified eps
                        </Badge>
                      {:else}
                        <Badge tone="neutral" size="xs">Unverified contents</Badge>
                      {/if}
                    </div>
                    <div class="pack-title" title={pack.name}>{pack.name}</div>
                    <div class="pack-meta">
                      <span>{pack.size > 0 ? formatResultSize(pack.size) : 'Size unknown'}</span>
                      {#if pack.seeders !== null}
                        <span>· {pack.seeders} seeders</span>
                      {/if}
                    </div>
                  </div>
                  <div class="pack-action">
                    <PrimaryButton
                      size="sm"
                      loading={isGrabbing}
                      disabled={isGrabbing}
                      onclick={() => void grabPackCandidate(pack)}
                    >
                      <Download size={14} aria-hidden="true" /> Grab pack
                    </PrimaryButton>
                  </div>
                </div>
              {/each}
            </div>
          {/if}
        {:else if activeTab === 'quality'}
          {#if plan.qualitySets.length === 0}
            <div class="panel-empty">No eligible quality groups found.</div>
          {:else}
            {#each plan.qualitySets as set (set.id)}
              <SmartGrabSetCard
                {set}
                expanded={expandedSetId === set.id}
                {isGrabbing}
                downloadedCount={plan.downloadedCount}
                badgeVariant="quality"
                onToggleFiles={() => toggleSet(set.id)}
                onGrab={() => grabSet(set)}
              />
            {/each}
          {/if}
        {:else}
          {#if sourceSets.length === 0 && plan.releaseGroupSets.length === 0}
            <div class="panel-empty">No eligible source or release groups found.</div>
          {:else}
            {#if sourceSets.length > 0}
              <h3 class="sub-heading"><Server size={14} aria-hidden="true" /> By source</h3>
              {#each sourceSets as set (set.id)}
                <SmartGrabSetCard
                  {set}
                  expanded={expandedSetId === set.id}
                  {isGrabbing}
                  downloadedCount={plan.downloadedCount}
                  badgeVariant="purple"
                  onToggleFiles={() => toggleSet(set.id)}
                  onGrab={() => grabSet(set)}
                />
              {/each}
            {/if}
            {#if plan.releaseGroupSets.length > 0}
              <h3 class="sub-heading"><Layers size={14} aria-hidden="true" /> By release group</h3>
              {#each plan.releaseGroupSets as set (set.id)}
                <SmartGrabSetCard
                  {set}
                  expanded={expandedSetId === set.id}
                  {isGrabbing}
                  downloadedCount={plan.downloadedCount}
                  badgeVariant="source"
                  onToggleFiles={() => toggleSet(set.id)}
                  onGrab={() => grabSet(set)}
                />
              {/each}
            {/if}
          {/if}
        {/if}
      </div>
    {/if}
  {/if}
</Modal>

<style>
  .sg-tabs {
    --tab-edge: var(--cui-control-border);
    display: flex;
    flex-wrap: nowrap;
    overflow-x: auto;
    gap: 4px;
    padding: 4px;
    margin-bottom: var(--cui-space-sm);
    border: 1px solid var(--tab-edge);
    border-radius: 0;
    clip-path: var(--cui-chamfer-sm);
    background:
      linear-gradient(135deg, var(--tab-edge) 0 5.5px, transparent 5.8px),
      linear-gradient(315deg, var(--tab-edge) 0 5.5px, transparent 5.8px),
      var(--cui-control-inset);
    background-origin: border-box;
  }

  .sg-tab {
    flex: 1 0 auto;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 6px;
    min-height: 36px;
    padding: 0 14px;
    border: 0;
    border-radius: 0;
    clip-path: var(--cui-chamfer-xs);
    background: transparent;
    color: var(--cui-text-secondary);
    font: 700 var(--cui-text-xs)/1 var(--cui-font-body);
    white-space: nowrap;
    cursor: pointer;
    transition:
      background-color var(--cui-duration-fast) var(--cui-ease-out),
      color var(--cui-duration-fast) var(--cui-ease-out),
      box-shadow var(--cui-duration-fast) var(--cui-ease-out);
  }

  .sg-tab:focus-visible {
    outline: 2px solid var(--cui-primary);
    outline-offset: -2px;
  }

  .sg-tab[aria-selected='true'] {
    color: var(--cui-primary);
    background: color-mix(in srgb, var(--cui-primary) 16%, var(--cui-surface-2));
    box-shadow:
      inset 0 1px 0 color-mix(in srgb, var(--cui-primary) 24%, transparent),
      0 0 10px color-mix(in srgb, var(--cui-primary) 18%, transparent);
  }

  @media (hover: hover) {
    .sg-tab:hover:not([aria-selected='true']) {
      color: var(--cui-text-primary);
      background: var(--cui-surface-hover);
    }
  }

  .tab-count {
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    font-size: 0.68rem;
    opacity: 0.85;
  }

  .sg-panel {
    min-height: 220px;
  }

  .sub-heading {
    display: flex;
    align-items: center;
    gap: 6px;
    margin: var(--cui-space-md) 0 var(--cui-space-xs);
    font-family: var(--cui-font-mono);
    font-size: 0.72rem;
    font-weight: 800;
    letter-spacing: 0.06em;
    text-transform: uppercase;
    color: var(--cui-text-secondary);
  }

  .facts {
    display: flex;
    flex-wrap: wrap;
    gap: var(--cui-space-xs);
    padding-block: var(--cui-space-sm);
    color: var(--cui-text-secondary);
    font: 400 var(--cui-text-xs) var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
  }

  .facts span {
    padding: 3px 8px;
    border: 1px solid var(--cui-line);
    clip-path: var(--cui-chamfer-xs);
  }

  .facts .warning {
    color: var(--cui-warning);
    border-color: var(--cui-tone-warning-border);
    background: var(--cui-tone-warning-bg);
  }

  .pack-caution {
    display: flex;
    align-items: center;
    gap: 8px;
    margin: 0 0 var(--cui-space-sm);
    padding: 8px 12px;
    border: 1px solid var(--cui-tone-warning-border);
    clip-path: var(--cui-chamfer-xs);
    background: var(--cui-tone-warning-bg);
    color: var(--cui-warning);
    font-size: var(--cui-text-xs);
  }

  .pack-list {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .pack-row {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto;
    align-items: center;
    gap: var(--cui-space-sm);
    padding: 12px 14px;
    border: 1px solid var(--cui-line);
    clip-path: var(--cui-chamfer-sm);
    background: var(--cui-surface-2);
  }

  .pack-info {
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .pack-badges {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
  }

  .pack-title {
    font-size: var(--cui-text-sm);
    font-weight: 700;
    color: var(--cui-text-primary);
    overflow-wrap: anywhere;
  }

  .pack-meta {
    display: flex;
    gap: 6px;
    font-family: var(--cui-font-mono);
    font-size: 0.72rem;
    color: var(--cui-text-secondary);
  }

  .pack-action {
    flex: none;
  }

  .panel-empty,
  .empty-state {
    min-height: 220px;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 0.65rem;
    text-align: center;
    color: var(--cui-text-secondary);
  }

  .panel-empty p,
  .empty-state p,
  .empty-state span:last-child {
    margin: 0;
  }

  .panel-empty span,
  .empty-state span:last-child {
    max-width: 48ch;
    font-size: var(--cui-text-xs);
    color: var(--cui-text-tertiary);
  }

  @media (max-width: 640px) {
    .pack-row {
      grid-template-columns: 1fr;
    }
    .pack-action :global(button) {
      width: 100%;
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .sg-tab {
      transition: none;
    }
  }
</style>
