<script lang="ts">
  import { Badge } from '@media-set/core-ui';
  import { getBackdropUrl, type TMDBCollection } from '$lib/services/tmdb';

  interface Stats {
    total_parts: number;
    owned: number;
    avg_score: number;
    total_votes: number;
  }

  interface Props {
    collection: TMDBCollection | null;
    loading: boolean;
    backdropLoaded?: boolean;
    stats: Stats | null;
  }

  let { collection, loading, backdropLoaded = $bindable(), stats }: Props = $props();
</script>

<header
  class="collection-hero"
  class:loading
  style={`background-image: url(/images/placeholder-banner.png)`}
>
  {#if collection?.backdrop_path}
    <div
      class="backdrop-real"
      class:loaded={backdropLoaded}
      style={`background-image: url(${getBackdropUrl(collection.backdrop_path, 'original')})`}
    ></div>
    <img
      src={getBackdropUrl(collection.backdrop_path, 'original')}
      alt=""
      class="hidden-loader"
      onload={() => (backdropLoaded = true)}
    />
  {/if}

  <div class="hero-overlay"></div>

  <div class="hero-content">
    <div class="intelligence-tag">COLLECTION_INTEL</div>
    <h1 class="collection-title">
      {#if loading}
        <div class="skeleton-title"></div>
      {:else}
        {collection?.name || 'Unknown Sequence'}
      {/if}
    </h1>

    {#if stats}
      <div class="hero-stats">
        <div class="hero-stat">
          <span class="stat-label">TOTAL_ITEMS</span>
          <span class="stat-value">{stats.total_parts}</span>
        </div>
        <div class="hero-stat">
          <span class="stat-label">IN_LIBRARY</span>
          <span class="stat-value owned">{stats.owned}/{stats.total_parts}</span>
        </div>
        <div class="hero-stat">
          <span class="stat-label">AVG_SCORE</span>
          <span class="stat-value">{stats.avg_score.toFixed(1)}</span>
        </div>
      </div>
    {/if}
  </div>
</header>

<style>
  .collection-hero {
    height: 500px;
    position: relative;
    background-size: cover;
    background-position: center 20%;
    display: flex;
    align-items: flex-end;
    padding: 3rem 4rem;
    overflow: hidden;
  }
  .backdrop-real {
    position: absolute;
    inset: 0;
    background-size: cover;
    background-position: center 25%;
    opacity: 0;
    transition: opacity 1s cubic-bezier(0.4, 0, 0.2, 1);
    transform: scale(1.05);
    animation: slowZoom 30s linear infinite alternate;
  }
  .backdrop-real.loaded {
    opacity: 0.7;
  }
  @keyframes slowZoom {
    0% {
      transform: scale(1.05);
    }
    to {
      transform: scale(1.15);
    }
  }
  .hero-overlay {
    position: absolute;
    inset: 0;
    background: linear-gradient(to bottom, #01020366, #010203cc, #010203);
    z-index: 1;
  }
  .hero-content {
    position: relative;
    z-index: 2;
    width: 100%;
  }
  .intelligence-tag {
    font-family: var(--font-mono, monospace);
    font-size: 0.7rem;
    font-weight: 800;
    color: var(--color-primary, #00f3ff);
    letter-spacing: 0.4em;
    margin-bottom: 1rem;
    opacity: 0.8;
  }
  .collection-title {
    font-size: clamp(1.4rem, 4.5vw, 3rem);
    font-weight: 900;
    margin: 0;
    text-transform: uppercase;
    letter-spacing: -0.02em;
    line-height: 0.95;
    background: linear-gradient(to bottom, #fff, #94a3b8);
    -webkit-background-clip: text;
    background-clip: text;
    -webkit-text-fill-color: transparent;
  }
  .hero-stats {
    display: flex;
    gap: 3rem;
    margin-top: 2rem;
  }
  .hero-stat {
    display: flex;
    flex-direction: column;
    gap: 0.25rem;
  }
  .stat-label {
    font-family: var(--font-mono, monospace);
    font-size: 0.6rem;
    font-weight: 900;
    color: #64748b;
    letter-spacing: 0.2em;
  }
  .stat-value {
    font-size: 1.5rem;
    font-weight: 900;
    color: var(--color-primary, #00f3ff);
    font-family: var(--font-heading, 'Outfit', sans-serif);
  }
  .stat-value.owned {
    color: #00ff80;
    text-shadow: 0 0 12px rgba(0, 255, 128, 0.3);
  }
  .skeleton-title {
    width: 60%;
    height: 4rem;
    background: #ffffff0d;
    border-radius: 8px;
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
  .hidden-loader {
    display: none;
  }
  @media (max-width: 1024px) {
    .collection-hero {
      padding: 3rem 2rem;
    }
    .collection-title {
      font-size: 3rem;
    }
  }
  @media (max-width: 768px) {
    .collection-hero {
      height: auto;
      min-height: 300px;
      padding: 5rem 1rem 2rem;
    }
    .hero-stats {
      gap: 1.5rem;
    }
    .stat-value {
      font-size: 1.2rem;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .backdrop-real,
    .skeleton-title {
      animation: none;
      transition: none;
    }
  }
</style>