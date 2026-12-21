<script lang="ts">
  import { CheckCheck } from 'lucide-svelte';
  import { Modal } from '@media-set/core-ui';
  import { smartGrabStore } from '$lib/stores/smartGrab';
  import { downloadStore } from '$lib/stores/downloads.svelte';
  import { toasts } from '$lib/stores/toasts';
  import { post } from '$lib/api/client';
  import type { GrabResponse } from '$lib/api/generated/GrabResponse';
  import SmartGrabHeader from './SmartGrabHeader.svelte';
  import SmartGrabRecommendedSection from './SmartGrabRecommendedSection.svelte';
  import SmartGrabSetSection from './SmartGrabSetSection.svelte';
  import {
    buildSmartGrabPlan,
    uniqueGrabFiles,
    type SmartGrabFile,
    type SmartGrabPlan,
    type SmartGrabSet,
  } from './smartGrabUtils';

  type SectionKey = 'quick' | 'quality' | 'release' | 'source';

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

  let expandedSection = $state<SectionKey | null>('quick');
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

  const hasOptions = $derived(
    plan.quickGrabScenarios.length > 0 ||
      plan.quickGrabInfo.count > 0 ||
      plan.qualitySets.length > 0 ||
      plan.releaseGroupSets.length > 0 ||
      plan.patternSets.length > 0,
  );

  function toggleSection(section: SectionKey) {
    expandedSection = expandedSection === section ? null : section;
  }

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

  const toggleSet = (id: string) => (expandedSetId = expandedSetId === id ? null : id);
</script>

<Modal
  open={$smartGrabStore.isOpen && !!$smartGrabStore.data}
  onClose={() => smartGrabStore.close()}
  maxWidth="900px"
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
      <SmartGrabRecommendedSection
        {plan}
        expanded={expandedSection === 'quick'}
        filesExpanded={expandedSetId === 'quick-grab'}
        {isGrabbing}
        onToggle={() => toggleSection('quick')}
        onToggleFiles={() => (expandedSetId = expandedSetId === 'quick-grab' ? null : 'quick-grab')}
        onGrab={grabQuick}
        onGrabScenario={grabScenario}
      />
      <SmartGrabSetSection
        title="BY QUALITY"
        icon="high_quality"
        meta={`${plan.qualitySets.length} group${plan.qualitySets.length === 1 ? '' : 's'}`}
        sets={plan.qualitySets}
        expanded={expandedSection === 'quality'}
        {expandedSetId}
        downloadedCount={plan.downloadedCount}
        {isGrabbing}
        onToggle={() => toggleSection('quality')}
        onToggleSet={toggleSet}
        onGrabSet={grabSet}
      />
      <SmartGrabSetSection
        title="BY RELEASE GROUP"
        icon="group_work"
        meta={`${plan.releaseGroupSets.length} group${plan.releaseGroupSets.length === 1 ? '' : 's'}`}
        sets={plan.releaseGroupSets}
        expanded={expandedSection === 'release'}
        {expandedSetId}
        downloadedCount={plan.downloadedCount}
        {isGrabbing}
        onToggle={() => toggleSection('release')}
        onToggleSet={toggleSet}
        onGrabSet={grabSet}
      />
      <SmartGrabSetSection
        title="BY SOURCE"
        icon="source"
        meta={`${sourceSets.length} source${sourceSets.length === 1 ? '' : 's'}`}
        sets={sourceSets}
        expanded={expandedSection === 'source'}
        {expandedSetId}
        downloadedCount={plan.downloadedCount}
        {isGrabbing}
        onToggle={() => toggleSection('source')}
        onToggleSet={toggleSet}
        onGrabSet={grabSet}
      />
    {/if}
  {/if}
</Modal>

<style>
  .empty-state {
    min-height: 260px;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 0.75rem;
    text-align: center;
    color: var(--cui-text-secondary);
  }

  .empty-state p,
  .empty-state span:last-child {
    margin: 0;
  }

  .empty-state span:last-child {
    font-size: 0.78rem;
    color: var(--cui-text-tertiary);
  }
</style>
