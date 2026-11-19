<script lang="ts">
  import { Badge, Button } from '@media-set/core-ui';
  import { animeFly } from '$lib/animations';
  import type { DiscoveryItemDto } from '$lib/api/generated/DiscoveryItemDto';

  interface Props {
    parts: DiscoveryItemDto[];
    loading: boolean;
    addingIds: Set<number>;
    downloadingIds: Set<number>;
    failedIds: Set<number>;
    onSearch: (event: MouseEvent, tmdbId: number, title: string, year?: number) => void;
    onAdd: (event: MouseEvent, tmdbId: number, title: string) => void;
  }

  let {
    parts,
    loading,
    addingIds,
    downloadingIds,
    failedIds,
    onSearch,
    onAdd,
  }: Props = $props();

  function isInLibrary(item: DiscoveryItemDto): boolean {
    return item.library !== null;
  }

  function isDownloading(tmdbId: number): boolean {
    return downloadingIds.has(tmdbId);
  }

  function isFailed(tmdbId: number): boolean {
    return failedIds.has(tmdbId);
  }

  function libraryStatus(item: DiscoveryItemDto): string {
    const tmdbId = item.tmdb_id;
    if (!tmdbId) return 'gray';
    if (isDownloading(tmdbId)) return 'purple';
    if (isFailed(tmdbId)) return 'red';
    if (!item.library) return 'gray';
    const monitored = item.library.monitored;
    const hasFile = item.library.has_file;
    if (monitored && hasFile) return 'green';
    if (monitored && !hasFile) return 'red';
    return 'yellow';
  }

  function statusColor(status: string): string {
    switch (status) {
      case 'purple':
        return '#a855f7';
      case 'red':
        return '#ef4444';
      case 'green':
        return '#22c55e';
      case 'yellow':
        return '#f59e0b';
      default:
        return '#6b7280';
    }
  }

  function formatYear(dateStr: string | null): number | undefined {
    if (!dateStr) return undefined;
    return new Date(dateStr).getFullYear();
  }

  let sortedParts = $derived.by(() => {
    return [...parts].sort(
      (a, b) =>
        new Date(a.release_date || 0).getTime() - new Date(b.release_date || 0).getTime(),
    );
  });
</script>

<section class="parts-section">
  <div class="section-header">
    <h3 class="section-label">Asset Sequence</h3>
    <span class="asset-count">{parts.length} ITEMS DETECTED</span>
  </div>

  <div class="collection-cards-grid">
    {#if loading}
      {#each [1, 2, 3, 4, 5, 6] as n (n)}
        <div class="card-skeleton"></div>
      {/each}
    {:else}
      {#each sortedParts as item (item.tmdb_id)}
        <article
          class="col-card"
          class:owned={isInLibrary(item)}
          in:animeFly={{ y: 20, delay: 100 }}
        >
          <div class="col-card-inner">
            {#if item.library}
              <div
                class="library-status-bar"
                style={`background:${statusColor(libraryStatus(item))}`}
              ></div>
            {/if}
            <img
              src={
                item.poster_path
                  ? `/api/images/w342/${item.poster_path}`
                  : '/images/placeholder-poster.svg'
              }
              alt={item.title}
              loading="lazy"
            />
            <div class="card-shine"></div>

            {#if item.release_date}
              <div class="year-badge-wrapper">
                <Badge
                  text={formatYear(item.release_date)?.toString()}
                  variant="default"
                  size="xs"
                  noDot
                />
              </div>
            {/if}

            <div class="card-overlay">
              <div class="overlay-top">
                <h3 class="card-title">
                  <a href={`/movie/${item.tmdb_id}`}>{item.title}</a>
                </h3>
                <div class="card-meta">
                  {#if item.vote_average && item.vote_average > 0}
                    <span class="meta-rating">
                      <span
                        class="material-icons"
                        style="font-size:0.75rem;vertical-align:middle;color:#f59e0b"
                        >star</span
                      >
                      {item.vote_average.toFixed(1)}
                    </span>
                  {/if}
                </div>
              </div>

              <div class="overlay-bottom">
                <div class="card-actions">
                  {#if item.tmdb_id}
                    <button
                      type="button"
                      class="collection-search-btn"
                      onclick={(e) => onSearch(e, item.tmdb_id!, item.title, formatYear(item.release_date))}
                    >
                      <span class="material-icons" style="font-size: 14px">manage_search</span>
                      Search
                    </button>
                    {#if !isInLibrary(item)}
                      <Button
                        size="sm"
                        variant="ghost"
                        icon={addingIds.has(item.tmdb_id) ? 'sync' : 'library_add'}
                        disabled={addingIds.has(item.tmdb_id)}
                        onclick={(e: MouseEvent) => onAdd(e, item.tmdb_id!, item.title)}
                        title="Add to Library"
                      ></Button>
                    {/if}
                  {/if}
                </div>
              </div>
            </div>
          </div>
        </article>
      {/each}
    {/if}
  </div>
</section>

<style>
  .parts-section {
    margin-bottom: 2rem;
  }
  .section-header {
    display: flex;
    justify-content: space-between;
    align-items: baseline;
    margin-bottom: 2rem;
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
  .asset-count {
    font-family: var(--font-mono, monospace);
    font-size: 0.65rem;
    font-weight: 900;
    color: #64748b;
    letter-spacing: 0.1em;
  }
  .collection-cards-grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(180px, 1fr));
    gap: 1rem;
    width: 100%;
    max-width: 100%;
  }
  @media (min-width: 1400px) {
    .collection-cards-grid {
      grid-template-columns: repeat(4, 1fr);
    }
  }
  .col-card {
    position: relative;
    aspect-ratio: 2/3;
    width: 100%;
    transition: transform 0.4s cubic-bezier(0.175, 0.885, 0.32, 1.275);
    z-index: 1;
  }
  .col-card:hover {
    transform: scale(1.05) translateY(-5px);
    z-index: 10;
  }
  .col-card-inner {
    position: relative;
    width: 100%;
    height: 100%;
    border-radius: 16px;
    overflow: hidden;
    background: #0a0f1e;
    border: 1px solid rgba(255, 255, 255, 0.05);
    box-shadow: 0 10px 30px #0000004d;
    transition: all 0.4s ease;
  }
  .col-card:hover .col-card-inner {
    border-color: #00f3ff66;
    box-shadow: 0 20px 50px -10px #00f3ff40;
  }
  .col-card.owned .col-card-inner {
    border-color: #00ff8026;
  }
  .col-card.owned:hover .col-card-inner {
    border-color: #00ff8066;
    box-shadow: 0 20px 50px -10px #00ff8033;
  }
  .col-card-inner img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    transition: transform 0.6s ease;
  }
  .col-card:hover img {
    transform: scale(1.1);
  }
  .library-status-bar {
    position: absolute;
    top: 0;
    left: 0;
    right: 0;
    height: 4px;
    z-index: 3;
    overflow: visible;
    box-shadow: 0 1px 6px #00000059;
  }
  .card-shine {
    position: absolute;
    inset: 0;
    background: linear-gradient(
      135deg,
      transparent 0%,
      rgba(255, 255, 255, 0.05) 50%,
      transparent 100%
    );
    transform: translate(-100%);
    transition: transform 0.6s ease;
    z-index: 1;
  }
  .col-card:hover .card-shine {
    transform: translate(100%);
  }
  .year-badge-wrapper {
    position: absolute;
    top: 0.75rem;
    right: 0.75rem;
    z-index: 5;
  }
  .card-overlay {
    position: absolute;
    inset: 0;
    display: flex;
    flex-direction: column;
    justify-content: flex-end;
    padding: 1.25rem;
    background: linear-gradient(
      to top,
      rgba(10, 15, 30, 0.98) 0%,
      rgba(10, 15, 30, 0.7) 40%,
      transparent 100%
    );
    z-index: 2;
    transition: all 0.3s ease;
  }
  .col-card:hover .card-overlay {
    background: linear-gradient(to top, #0a0f1e, #0a0f1ecc 60%);
  }
  .overlay-top {
    transform: translateY(0);
    transition: transform 0.4s ease;
  }
  .col-card:hover .overlay-top {
    transform: translateY(-8px);
  }
  .card-title {
    margin: 0 0 0.4rem;
    font-size: 1rem;
    font-weight: 800;
    color: #fff;
    line-height: 1.3;
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }
  .card-title a {
    color: inherit;
    text-decoration: none;
  }
  .card-title a:focus-visible {
    outline: 2px solid var(--color-primary);
    outline-offset: 3px;
  }
  .card-meta {
    display: flex;
    align-items: center;
    gap: 0.75rem;
    font-size: 0.8rem;
    color: #ffffffb3;
    margin-bottom: 0.5rem;
  }
  .meta-rating {
    display: flex;
    align-items: center;
    gap: 3px;
  }
  .overlay-bottom {
    max-height: 120px;
    opacity: 1;
    overflow: visible;
    margin-top: 0.5rem;
    transition: all 0.4s ease;
  }
  .card-actions {
    display: flex;
    gap: 0.5rem;
    align-items: center;
    pointer-events: auto;
  }
  .collection-search-btn {
    flex: 1;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 0.35rem;
    padding: 0.45rem 0.8rem;
    font-family: var(--font-mono, monospace);
    font-size: 0.65rem;
    font-weight: 800;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: #00f3ff;
    background: #0a1018b8;
    border: 1px solid rgba(0, 243, 255, 0.45);
    border-radius: 8px;
    cursor: pointer;
    pointer-events: auto;
    transition: all 0.2s ease;
  }
  .collection-search-btn:hover {
    color: #fff;
    border-color: #fff;
    box-shadow: 0 0 16px #00f3ff59;
  }
  .collection-search-btn:active {
    transform: translateY(1px);
  }
  .card-actions :global(.flasharr-btn) {
    pointer-events: auto !important;
  }
  .card-skeleton {
    aspect-ratio: 2/3;
    border-radius: 16px;
    background: #ffffff08;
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
  @media (max-width: 768px) {
    .overlay-bottom {
      max-height: 120px;
      opacity: 1;
    }
    .collection-cards-grid {
      grid-template-columns: repeat(2, minmax(0, 1fr));
      gap: 0.85rem;
    }
    .card-actions {
      gap: 0.35rem;
    }
    .card-actions :global(.flasharr-btn) {
      min-height: 44px;
    }
    .section-header {
      align-items: flex-start;
      gap: 0.75rem;
      flex-wrap: wrap;
      margin-bottom: 1rem;
    }
    .asset-count {
      white-space: normal;
    }
  }
  @media (max-width: 480px) {
    .collection-cards-grid {
      grid-template-columns: repeat(auto-fill, minmax(140px, 1fr));
      gap: 1rem;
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