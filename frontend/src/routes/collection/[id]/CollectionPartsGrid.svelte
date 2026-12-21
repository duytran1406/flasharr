<script lang="ts">
  import { resolve } from '$app/paths';
  import { ListPlus, RefreshCw, Search, Star } from 'lucide-svelte';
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

  let { parts, loading, addingIds, downloadingIds, failedIds, onSearch, onAdd }: Props = $props();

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
        return 'var(--cui-accent)';
      case 'red':
        return 'var(--cui-danger)';
      case 'green':
        return 'var(--cui-secondary)';
      case 'yellow':
        return 'var(--cui-gold)';
      default:
        return 'var(--cui-text-tertiary)';
    }
  }

  function formatYear(dateStr: string | null): number | undefined {
    if (!dateStr) return undefined;
    return new Date(dateStr).getFullYear();
  }

  let sortedParts = $derived.by(() => {
    return parts.toSorted(
      (a, b) => new Date(a.release_date || 0).getTime() - new Date(b.release_date || 0).getTime(),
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
              src={item.poster_path
                ? `/api/images/w342/${item.poster_path}`
                : '/images/placeholder-poster.svg'}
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
                  <a href={resolve('/movie/[id]', { id: String(item.tmdb_id) })}>{item.title}</a>
                </h3>
                <div class="card-meta">
                  {#if item.vote_average && item.vote_average > 0}
                    <span class="meta-rating">
                      <Star size={12} color="var(--cui-gold)" aria-hidden="true" />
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
                      onclick={(e) =>
                        onSearch(e, item.tmdb_id!, item.title, formatYear(item.release_date))}
                    >
                      <Search size={14} aria-hidden="true" />
                      Search
                    </button>
                    {#if !isInLibrary(item)}
                      <Button
                        size="sm"
                        variant="ghost"
                        disabled={addingIds.has(item.tmdb_id)}
                        onclick={(e: MouseEvent) => onAdd(e, item.tmdb_id!, item.title)}
                        aria-label={`Add ${item.title} to library`}
                        title="Add to Library"
                        >{#if addingIds.has(item.tmdb_id)}<RefreshCw
                            size={16}
                            aria-hidden="true"
                          />{:else}<ListPlus size={16} aria-hidden="true" />{/if}</Button
                      >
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
    font-family: var(--cui-font-mono);
    font-size: 0.75rem;
    font-weight: 900;
    color: var(--cui-primary);
    text-transform: uppercase;
    letter-spacing: 0.25em;
    margin-bottom: 1.5rem;
    display: flex;
    align-items: center;
    gap: 1rem;
  }
  .section-label::after {
    content: '';
    flex: 1;
    height: 1px;
    background: linear-gradient(
      to right,
      color-mix(in srgb, var(--cui-primary) 24%, transparent),
      transparent
    );
  }
  .asset-count {
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    font-size: 0.65rem;
    font-weight: 900;
    color: var(--cui-text-tertiary);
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
      grid-template-columns: repeat(4, minmax(0, 1fr));
    }
  }
  .col-card {
    position: relative;
    aspect-ratio: 2/3;
    width: 100%;
    transition: transform var(--cui-duration-slow) cubic-bezier(0.25, 1, 0.5, 1);
    z-index: 1;
  }
  .col-card:hover {
    transform: scale(1.03) translateY(-4px);
    z-index: 10;
  }
  .col-card-inner {
    position: relative;
    width: 100%;
    height: 100%;
    border-radius: var(--cui-radius-md);
    overflow: hidden;
    background: var(--cui-surface-2);
    border: 1px solid var(--cui-glass-border);
    box-shadow: var(--cui-shadow-glass);
    transition:
      border-color var(--cui-duration-base) var(--cui-ease-standard),
      box-shadow var(--cui-duration-base) var(--cui-ease-standard);
  }
  .col-card:hover .col-card-inner {
    border-color: color-mix(in srgb, var(--cui-primary) 45%, var(--cui-glass-border));
    box-shadow: var(--cui-shadow-glass-hover);
  }
  .col-card.owned .col-card-inner {
    border-color: color-mix(in srgb, var(--cui-secondary) 22%, var(--cui-glass-border));
  }
  .col-card.owned:hover .col-card-inner {
    border-color: color-mix(in srgb, var(--cui-secondary) 50%, var(--cui-glass-border));
    box-shadow: 0 20px 50px -10px color-mix(in srgb, var(--cui-secondary) 22%, transparent);
  }
  .col-card-inner img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    transition: transform 0.6s ease;
  }
  .col-card:hover img {
    transform: scale(1.08);
  }
  .library-status-bar {
    position: absolute;
    top: 0;
    left: 0;
    right: 0;
    height: 3px;
    z-index: 3;
    overflow: visible;
  }
  .card-shine {
    position: absolute;
    inset: 0;
    background: linear-gradient(
      135deg,
      transparent 0%,
      var(--cui-surface-hover) 50%,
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
      color-mix(in srgb, var(--cui-surface-0) 96%, transparent) 0%,
      color-mix(in srgb, var(--cui-surface-0) 68%, transparent) 42%,
      transparent 100%
    );
    z-index: 2;
    transition: background var(--cui-duration-base) var(--cui-ease-standard);
  }
  .col-card:hover .card-overlay {
    background: linear-gradient(
      to top,
      var(--cui-surface-0),
      color-mix(in srgb, var(--cui-surface-0) 82%, transparent) 60%
    );
  }
  .overlay-top {
    transform: translateY(0);
    transition: transform 0.4s ease;
  }
  .col-card:hover .overlay-top {
    transform: translateY(-6px);
  }
  .card-title {
    margin: 0 0 0.4rem;
    font-size: 1rem;
    font-weight: 800;
    color: var(--cui-text-primary);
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
    outline: 2px solid var(--cui-primary);
    outline-offset: 3px;
  }
  .card-meta {
    display: flex;
    align-items: center;
    gap: 0.75rem;
    font-size: 0.8rem;
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    color: var(--cui-text-secondary);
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
    min-height: 34px;
    padding: 0.45rem 0.8rem;
    font-family: var(--cui-font-mono);
    font-size: 0.65rem;
    font-weight: 800;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--cui-primary);
    background: var(--cui-glass-heavy);
    border: 1px solid color-mix(in srgb, var(--cui-primary) 45%, var(--cui-glass-border));
    border-radius: var(--cui-radius-control, 8px);
    cursor: pointer;
    pointer-events: auto;
    transition:
      color var(--cui-duration-fast) var(--cui-ease-standard),
      border-color var(--cui-duration-fast) var(--cui-ease-standard),
      box-shadow var(--cui-duration-fast) var(--cui-ease-standard);
  }
  .collection-search-btn:hover,
  .collection-search-btn:focus-visible {
    color: var(--cui-text-primary);
    border-color: var(--cui-primary);
    box-shadow: var(--cui-glow-primary);
  }
  .collection-search-btn:active {
    transform: translateY(1px);
  }
  .card-actions :global(.flasharr-btn) {
    pointer-events: auto !important;
  }
  .card-skeleton {
    aspect-ratio: 2/3;
    border-radius: var(--cui-radius-md);
    background: var(--cui-surface-hover);
    border: 1px solid var(--cui-glass-border);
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
