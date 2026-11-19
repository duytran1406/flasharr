<script lang="ts">
  import { Badge, Button } from '@media-set/core-ui';
  import type { TMDBMovieDetails } from '$lib/services/tmdb';
  import { formatDiskSize, type RadarrMovie } from '$lib/stores/arr';

  interface Props {
    movie: TMDBMovieDetails | null;
    loading: boolean;
    inLibrary: boolean;
    libraryMovie: RadarrMovie | null;
    addingToLibrary: boolean;
    onSmartSearch: () => void;
    onAddToLibrary: () => void;
    compact?: boolean;
  }

  let {
    movie,
    loading,
    inLibrary,
    libraryMovie,
    addingToLibrary,
    onSmartSearch,
    onAddToLibrary,
    compact = false,
  }: Props = $props();

  function formatCurrency(val: number): string {
    if (!val) return 'N/A';
    return new Intl.NumberFormat('en-US', {
      style: 'currency',
      currency: 'USD',
      maximumFractionDigits: 0,
    }).format(val);
  }

  function formatScore(score: number): number {
    return Math.round(score * 10);
  }

  // Get specific release dates (Theatrical, Digital, Physical)
  let releaseInfo = $derived.by(() => {
    if (!movie?.release_dates) return null;
    const us = movie.release_dates.results.find((r) => r.iso_3166_1 === 'US');
    if (!us) return null;

    const info: Record<string, string> = {};
    us.release_dates.forEach((rd) => {
      const date = new Date(rd.release_date).toLocaleDateString('en-US', {
        month: 'long',
        day: 'numeric',
        year: 'numeric',
      });
      if (rd.type === 3) info.Theatrical = date;
      if (rd.type === 4) info.Digital = date;
      if (rd.type === 5) info.Physical = date;
    });
    return info;
  });

  let tags = $derived(movie?.keywords?.keywords || []);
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
    {:else if movie}
      <div class="info-row">
        <span class="label">Status</span>
        <span class="value" style="color: var(--color-primary)">{movie.status}</span>
      </div>

      {#if releaseInfo}
        <div class="info-section-label">Release Dates</div>
        {#each Object.entries(releaseInfo) as [type, date] (type)}
          <div class="info-row">
            <span class="label" style="font-weight: 500; opacity: 0.8; padding-left: 0.5rem">{type}</span>
            <span class="value">{date}</span>
          </div>
        {/each}
      {:else}
        <div class="info-row">
          <span class="label">Release Date</span>
          <span class="value">{new Date(movie.release_date).toLocaleDateString()}</span>
        </div>
      {/if}

      <div class="info-section-label">Intelligence Scores</div>
      <div class="info-row">
        <span class="label">TMDB SCORE</span>
        <span class="value">{formatScore(movie.vote_average)}%</span>
      </div>
      {#if movie.external_ids?.imdb_id}
        <div class="info-row">
          <span class="label">IMDB SCORE</span>
          <span class="value">{movie.vote_average.toFixed(1)}</span>
        </div>
      {/if}

      <div class="info-section-label">Financials</div>
      {#if movie.budget > 0}
        <div class="info-row">
          <span class="label">Budget</span>
          <span class="value">{formatCurrency(movie.budget)}</span>
        </div>
      {/if}
      {#if movie.revenue > 0}
        <div class="info-row">
          <span class="label">Revenue</span>
          <span class="value">{formatCurrency(movie.revenue)}</span>
        </div>
      {/if}

      <div class="info-row">
        <span class="label">Language</span>
        <span class="value">{movie.original_language.toUpperCase()}</span>
      </div>

      <div class="external-links">
        <a
          href="https://www.themoviedb.org/movie/{movie.id}"
          target="_blank"
          class="link-icon"
          title="TMDB"
        >
          <img
            src="https://www.themoviedb.org/assets/2/v4/logos/v2/blue_square_2-d537fb228cf3ded904ef09b136fe3fec72548ebc1fea3fbbd1ad9e36364db38b.svg"
            alt="TMDB"
          />
        </a>
        {#if movie.external_ids?.imdb_id}
          <a
            href="https://www.imdb.com/title/{movie.external_ids.imdb_id}"
            target="_blank"
            class="link-icon"
            title="IMDb"
          >
            <img
              src="https://upload.wikimedia.org/wikipedia/commons/6/69/IMDB_Logo_2016.svg"
              alt="IMDb"
            />
          </a>
        {/if}
      </div>

      {#if inLibrary && libraryMovie}
        <div class="info-section-label">Library Data</div>
        <div class="info-row">
          <span class="label">Monitored</span>
          <span class="value" style="color: {libraryMovie.monitored ? '#34d399' : '#94a3b8'}">
            {libraryMovie.monitored ? 'Yes' : 'No'}
          </span>
        </div>
        <div class="info-row">
          <span class="label">File Status</span>
          <span class="value" style="color: {libraryMovie.hasFile ? '#34d399' : '#ef4444'}">
            {libraryMovie.hasFile ? 'Acquired' : 'Missing'}
          </span>
        </div>
        {#if libraryMovie.sizeOnDisk && libraryMovie.sizeOnDisk > 0}
          <div class="info-row">
            <span class="label">On Disk</span>
            <span class="value">{formatDiskSize(libraryMovie.sizeOnDisk)}</span>
          </div>
        {/if}
      {/if}
    {/if}
  </div>

  {#if tags.length > 0}
    <div class="keywords-panel">
      {#each tags.slice(0, 10) as tag (tag.id ?? tag.name)}
        <span class="keyword-tag">{tag.name}</span>
      {/each}
    </div>
  {/if}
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
  .detail-sidebar.compact .stats-panel,
  .detail-sidebar.compact .keywords-panel {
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
  .external-links {
    display: flex;
    justify-content: center;
    gap: 1.5rem;
    padding: 1.5rem;
    border-top: 1px solid rgba(255, 255, 255, 0.08);
    background: #0003;
  }
  .link-icon {
    width: 40px;
    height: 24px;
    display: flex;
    align-items: center;
    justify-content: center;
    opacity: 0.5;
    transition: all 0.3s;
    filter: grayscale(1);
  }
  .link-icon:hover {
    opacity: 1;
    filter: grayscale(0);
    transform: scale(1.1);
  }
  .link-icon img {
    max-width: 100%;
    max-height: 100%;
    object-fit: contain;
  }
  .keywords-panel {
    margin-top: 1.5rem;
    display: flex;
    flex-wrap: wrap;
    gap: 0.5rem;
    padding: 0.5rem;
  }
  .keyword-tag {
    background: #ffffff0d;
    border: 1px solid rgba(255, 255, 255, 0.1);
    padding: 0.35rem 0.75rem;
    font-size: 0.65rem;
    font-weight: 600;
    color: var(--text-muted);
    transition: all 0.2s;
    cursor: default;
    clip-path: polygon(
      4px 0%,
      100% 0%,
      100% calc(100% - 4px),
      calc(100% - 4px) 100%,
      0% 100%,
      0% 4px
    );
  }
  .keyword-tag:hover {
    background: #00f3ff1a;
    color: var(--color-primary);
    border-color: #00f3ff4d;
  }
  @media (max-width: 768px) {
    .detail-sidebar {
      display: none;
    }
  }
</style>