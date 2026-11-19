<script lang="ts">
  import { page } from '$app/state';
  import { collectionDetail } from '$lib/stores/collection-detail.svelte';
  import { post } from '$lib/api/client';
  import type { AddTitleRequest } from '$lib/api/generated/AddTitleRequest';
  import { toasts } from '$lib/stores/toasts';
  import { ui, type SmartSearchDownloadResult } from '$lib/stores/ui.svelte';
  import { Badge } from '@media-set/core-ui';
  import CollectionDetailHero from './CollectionDetailHero.svelte';
  import CollectionPartsGrid from './CollectionPartsGrid.svelte';
  import CollectionSidebar from './CollectionSidebar.svelte';

  const collectionId = $derived(page.params.id as string);

  let backdropLoaded = $state(false);
  let addingIds = $state<Set<number>>(new Set());
  let downloadingIds = $state<Set<number>>(new Set());
  let failedIds = $state<Set<number>>(new Set());

  $effect(() => {
    if (collectionId) {
      backdropLoaded = false;
      collectionDetail.load(collectionId);
    }
    return () => {
      collectionDetail.reset();
    };
  });

  let stats = $derived.by(() => {
    const page = collectionDetail.page;
    if (!page?.items) return null;
    const parts = page.items;
    const ownedCount = parts.filter((p) => p.library !== null).length;
    return {
      total_parts: parts.length,
      owned: ownedCount,
      avg_score:
        parts.reduce((acc, p) => acc + (p.vote_average || 0), 0) / parts.length,
    };
  });

  function handleDownloadResult(result: SmartSearchDownloadResult) {
    if (!result?.tmdbId) return;
    if (result.success) {
      downloadingIds = new Set([...downloadingIds, result.tmdbId]);
    } else {
      failedIds = new Set([...failedIds, result.tmdbId]);
    }
  }

  function openSmartSearch(tmdbId: number, title: string, year?: number) {
    ui.openSmartSearch(
      {
        tmdbId: String(tmdbId),
        type: 'movie',
        title,
        year,
      },
      {
        context: { source: 'collection', tmdbId },
        onDownloadResult: handleDownloadResult,
      },
    );
  }

  async function handleAddToLibrary(tmdbId: number, title: string) {
    if (addingIds.has(tmdbId)) return;
    addingIds = new Set([...addingIds, tmdbId]);
    try {
      const request: AddTitleRequest = {
        tmdb_id: tmdbId,
        tvdb_id: null,
        root_folder_id: null,
        quality_profile_id: null,
        monitored: null,
        tags: [],
        season_folder: null,
        search_on_add: null,
      };
      await post('/api/library/movies', request);
      toasts.success(`"${title}" added to library`);
      await collectionDetail.load(collectionId);
    } catch (err) {
      toasts.error(err instanceof Error ? err.message : 'Failed to add to library');
    } finally {
      addingIds = new Set([...addingIds].filter((id) => id !== tmdbId));
    }
  }

  function handleSearchClick(event: MouseEvent, tmdbId: number, title: string, year?: number) {
    event.preventDefault();
    event.stopPropagation();
    queueMicrotask(() => {
      failedIds = new Set([...failedIds].filter((id) => id !== tmdbId));
      openSmartSearch(tmdbId, title, year);
    });
  }

  function handleAddClick(event: MouseEvent, tmdbId: number, title: string) {
    event.preventDefault();
    event.stopPropagation();
    handleAddToLibrary(tmdbId, title);
  }
</script>

<div class="collection-view">
  <div class="view-container">
    <button
      class="detail-back"
      type="button"
      onclick={() => window.history.back()}
    >
      <span class="material-icons" aria-hidden="true">arrow_back</span>
      Back
    </button>

    <CollectionDetailHero
      header={collectionDetail.page?.header}
      loading={collectionDetail.loading}
      bind:backdropLoaded
      {stats}
    />

    <div class="collection-grid-container">
      <section class="mobile-telemetry" aria-label="Collection telemetry">
        <span>{collectionDetail.page?.items.length || 0} items</span>
        {#if stats}
          <span>{stats.owned}/{stats.total_parts} in library</span>
        {/if}
      </section>

      <div class="main-column">
        <section class="overview-section glass-panel">
          <div class="section-badge-wrapper">
            <Badge variant="success">BRIEFING</Badge>
          </div>
          <h3 class="section-label">Operational Overview</h3>
          {#if collectionDetail.loading}
            <div class="skeleton-text"></div>
            <div class="skeleton-text"></div>
            <div class="skeleton-text" style="width: 60%"></div>
          {:else}
            <p class="overview-text">
              {collectionDetail.page?.header?.overview || 'No intelligence report found for this collection fragment.'}
            </p>
          {/if}
        </section>

        <CollectionPartsGrid
          parts={collectionDetail.page?.items || []}
          loading={collectionDetail.loading}
          {addingIds}
          {downloadingIds}
          {failedIds}
          onSearch={handleSearchClick}
          onAdd={handleAddClick}
        />
      </div>

      <CollectionSidebar
        header={collectionDetail.page?.header}
        collectionId={collectionId}
        {stats}
      />
    </div>
  </div>
</div>

<style>
  .collection-view {
    width: 100%;
    min-height: 100vh;
    background: #010203;
    color: #e2e8f0;
    padding-bottom: max(5rem, env(safe-area-inset-bottom));
  }
  .detail-back {
    position: relative;
    z-index: 4;
    display: inline-flex;
    align-items: center;
    gap: 0.4rem;
    min-height: 44px;
    margin: 0.75rem 4rem -3.75rem;
    padding: 0.5rem 0.75rem;
    border: 1px solid rgba(255, 255, 255, 0.16);
    border-radius: 8px;
    background: #0a0f19b8;
    color: #fff;
    font: 700 0.75rem var(--font-mono, monospace);
    letter-spacing: 0.08em;
    text-transform: uppercase;
    cursor: pointer;
  }
  .detail-back:hover,
  .detail-back:focus-visible {
    border-color: var(--color-primary);
    color: var(--color-primary);
  }
  .detail-back .material-icons {
    font-size: 1rem;
  }
  .view-container {
    max-width: 1440px;
    margin: 0 auto;
  }
  .collection-grid-container {
    display: grid;
    grid-template-columns: 1fr 340px;
    gap: 2rem;
    padding: 0 4rem;
    margin-top: -2rem;
    position: relative;
    z-index: 3;
  }
  .mobile-telemetry {
    display: none;
  }
  .main-column {
    display: flex;
    flex-direction: column;
    gap: 3rem;
  }
  .glass-panel {
    background: #080a0fb3;
    border: 1px solid rgba(255, 255, 255, 0.08);
    -webkit-backdrop-filter: blur(20px);
    backdrop-filter: blur(20px);
    padding: 2rem;
    position: relative;
    clip-path: polygon(
      0% 0%,
      calc(100% - 20px) 0%,
      100% 20px,
      100% 100%,
      20px 100%,
      0% calc(100% - 20px)
    );
  }
  .section-badge-wrapper {
    position: absolute;
    top: -12px;
    right: 2rem;
  }
  .section-label {
    font-family: var(--font-mono, monospace);
    font-size: 0.75rem;
    font-weight: 900;
    color: var(--color-primary, #00f3ff);
    text-transform: uppercase;
    letter-spacing: 0.25em;
    margin-bottom: 1.5rem;
    display: flex;
    align-items: center;
    gap: 1rem;
  }
  .section-label:after {
    content: '';
    flex: 1;
    height: 1px;
    background: linear-gradient(to right, rgba(0, 243, 255, 0.2), transparent);
  }
  .overview-text {
    font-size: 1rem;
    line-height: 1.8;
    color: #94a3b8;
    max-width: 900px;
  }
  .skeleton-text {
    width: 100%;
    height: 1rem;
    background: #ffffff0d;
    margin-bottom: 0.75rem;
    border-radius: 4px;
    animation: shimmer 2s infinite linear;
  }
  @keyframes shimmer {
    0% {
      opacity: 0.5;
    }
    50% {
      opacity: 0.8;
    }
    to {
      opacity: 0.5;
    }
  }
  @media (max-width: 1024px) {
    .collection-grid-container {
      grid-template-columns: 1fr;
      padding: 0 2rem;
    }
  }
  @media (max-width: 768px) {
    .detail-back {
      margin: 0.5rem 1rem -2.75rem;
    }
    .collection-grid-container {
      padding: 0 1rem;
      margin-top: -1rem;
      gap: 1rem;
    }
    .mobile-telemetry {
      display: flex;
      grid-column: 1;
      gap: 0.75rem;
      flex-wrap: wrap;
      padding: 0.7rem 0.8rem;
      border: 1px solid rgba(255, 255, 255, 0.1);
      background: #080a0fb8;
      font: 700 0.7rem var(--font-mono, monospace);
      color: #94a3b8;
      text-transform: uppercase;
      letter-spacing: 0.06em;
    }
    .glass-panel {
      padding: 1.25rem;
      clip-path: none;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    *,
    *::before,
    *::after {
      animation-duration: 0.01ms !important;
      animation-iteration-count: 1 !important;
      transition-duration: 0.01ms !important;
      scroll-behavior: auto !important;
    }
  }
</style>