<script lang="ts">
  import { Badge, Button } from '@media-set/core-ui';
  import type { DiscoveryItemDto } from '$lib/api/generated/DiscoveryItemDto';
  import type { LibraryStateDto } from '$lib/api/generated/LibraryStateDto';

  interface Props {
    item: DiscoveryItemDto | null;
    loading: boolean;
    addingToLibrary: boolean;
    onSmartSearch: () => void;
    onAddToLibrary: () => void;
    compact?: boolean;
  }

  let {
    item,
    loading,
    addingToLibrary,
    onSmartSearch,
    onAddToLibrary,
    compact = false,
  }: Props = $props();

  let inLibrary = $derived(item?.library !== null);
  let library = $derived(item?.library);

  function formatScore(score: number | null): number {
    if (score === null) return 0;
    return Math.round(score * 10);
  }

  function formatDate(dateStr: string | null): string {
    if (!dateStr) return 'N/A';
    return new Date(dateStr).toLocaleDateString();
  }
</script>

<aside class="detail-sidebar" class:compact>
  <div class="action-panel glass-panel">
    {#if inLibrary}
      <div class="mb-2 w-full">
        <Badge variant="success" size="sm" class="w-full justify-center rounded-lg">
          <span class="material-icons" style="font-size: 13px">video_library</span>
          IN LIBRARY
        </Badge>
      </div>
    {/if}
    <Button icon="manage_search" size="md" width="100%" disabled={loading} onclick={onSmartSearch}
      >Smart Search</Button
    >
    {#if !inLibrary && !loading}
      <Button
        variant="ghost"
        icon="library_add"
        size="md"
        width="100%"
        disabled={addingToLibrary}
        onclick={onAddToLibrary}
        >{addingToLibrary ? 'Adding...' : 'Add to Library'}</Button
      >
    {/if}
    <!-- TODO(M7-13): Edit, Refresh, Rename, Delete buttons -->
  </div>

  <div class="stats-panel glass-panel">
    {#if loading}
      {#each [1, 2, 3, 4] as n (n)}
        <div class="info-row">
          <div class="skeleton skeleton-small-text" style="width: 40%"></div>
          <div class="skeleton skeleton-small-text" style="width: 30%"></div>
        </div>
      {/each}
    {:else if item}
      <div class="info-row">
        <span class="label">Release Date</span>
        <span class="value">{formatDate(item.release_date)}</span>
      </div>

      <div class="info-section-label">Intelligence Scores</div>
      <div class="info-row">
        <span class="label">TMDB SCORE</span>
        <span class="value">{formatScore(item.vote_average)}%</span>
      </div>

      {#if inLibrary && library}
        <div class="info-section-label">Library Data</div>
        <div class="info-row">
          <span class="label">Monitored</span>
          <span class="value" style="color: {library.monitored ? '#34d399' : '#94a3b8'}">
            {library.monitored ? 'Yes' : 'No'}
          </span>
        </div>
        <div class="info-row">
          <span class="label">File Status</span>
          <span class="value" style="color: {library.has_file ? '#34d399' : '#ef4444'}">
            {library.has_file ? 'Acquired' : 'Missing'}
          </span>
        </div>
        {#if library.quality_profile}
          <div class="info-row">
            <span class="label">Quality Profile</span>
            <span class="value">{library.quality_profile}</span>
          </div>
        {/if}
        {#if library.tags.length > 0}
          <div class="info-row">
            <span class="label">Tags</span>
            <span class="value">{library.tags.join(', ')}</span>
          </div>
        {/if}
      {/if}
    {/if}
  </div>
</aside>

<style>
  .skeleton {
    position: relative;
    overflow: hidden;
    border-radius: 4px;
  }
  .skeleton:after {
    content: '';
    position: absolute;
    inset: 0;
    background: linear-gradient(90deg, transparent, rgba(255, 255, 255, 0.05), transparent);
    animation: shimmer 2s infinite linear;
  }
  @keyframes shimmer {
    0% {
      transform: translate(-100%);
    }
    to {
      transform: translate(100%);
    }
  }
  .skeleton-small-text {
    width: 80%;
    height: 0.8rem;
    margin-bottom: 0.4rem;
  }
  .detail-sidebar {
    position: relative;
    z-index: 5;
    display: flex;
    flex-direction: column;
    gap: 1.5rem;
  }
  .detail-sidebar.compact .stats-panel {
    display: none;
  }
  .action-panel {
    padding: 1.5rem;
    background: #00f3ff0d;
    border: 1px solid rgba(0, 243, 255, 0.2);
    position: relative;
    overflow: hidden;
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
  }
  .action-panel:before {
    content: '';
    position: absolute;
    top: 0;
    left: 0;
    width: 4px;
    height: 100%;
    background: var(--color-primary);
    box-shadow: 0 0 15px var(--color-primary);
  }
  .stats-panel {
    padding: 0.5rem 0;
    border: 1px solid rgba(255, 255, 255, 0.08);
    background: #0a0f1999;
    -webkit-backdrop-filter: blur(20px);
    backdrop-filter: blur(20px);
    overflow: hidden;
    position: relative;
  }
  .stats-panel:after {
    content: '';
    position: absolute;
    bottom: 0;
    right: 0;
    width: 20px;
    height: 20px;
    background: linear-gradient(135deg, transparent 50%, rgba(0, 243, 255, 0.2) 50%);
    pointer-events: none;
  }
  .info-row {
    display: flex;
    justify-content: space-between;
    align-items: center;
    padding: 0.9rem 1.5rem;
    border-bottom: 1px solid rgba(255, 255, 255, 0.03);
    transition: all 0.2s;
  }
  .info-row:hover {
    background: #00f3ff0d;
    padding-left: 1.75rem;
  }
  .info-row:last-child {
    border-bottom: none;
  }
  .info-row .label {
    font-size: 0.65rem;
    font-weight: 800;
    color: var(--text-muted);
    text-transform: uppercase;
    letter-spacing: 0.15em;
    font-family: var(--font-mono, monospace);
  }
  .info-row .value {
    font-size: 0.9rem;
    font-weight: 700;
    color: var(--text-primary);
    font-family: var(--font-mono, monospace);
  }
  .info-section-label {
    padding: 1rem 1.5rem 0.5rem;
    font-size: 0.6rem;
    font-weight: 900;
    color: var(--color-primary);
    text-transform: uppercase;
    letter-spacing: 0.25em;
    background: #00f3ff0d;
    border-top: 1px solid rgba(0, 243, 255, 0.1);
  }
  @media (max-width: 768px) {
    .detail-sidebar {
      display: none;
    }
  }
</style>