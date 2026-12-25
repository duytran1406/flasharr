<script lang="ts">
  import { Play, Star } from 'lucide-svelte';
  import { getYear, type TMDBTVShowDetails } from '$lib/services/tmdb';
  import { resolveMediaBackdropSrc, resolveMediaPosterSrc } from '$lib/services/libraryCrud';

  export interface LibraryProgress {
    pct: number;
    acquired: number;
    total: number;
    sizeOnDisk: number;
  }

  interface Props {
    tv: TMDBTVShowDetails | null;
    loading: boolean;
    posterLoaded?: boolean;
    backdropLoaded?: boolean;
    onWatchTrailer?: () => void;
  }

  let {
    tv,
    loading,
    posterLoaded = $bindable(),
    backdropLoaded = $bindable(),
    onWatchTrailer,
  }: Props = $props();

  let failedPosterSrc = $state<string | null>(null);
  let failedBackdropSrc = $state<string | null>(null);

  const posterSrc = $derived.by(() => {
    const src = resolveMediaPosterSrc(tv?.poster_path, 'w500');
    return src && src !== failedPosterSrc ? src : null;
  });

  const backdropSrc = $derived.by(() => {
    const src = resolveMediaBackdropSrc(tv?.backdrop_path, 'w1280');
    return src && src !== failedBackdropSrc ? src : null;
  });
</script>

<div
  class="detail-hero title-stage"
  class:skeleton-bg={loading}
  style="background-image: url(/images/placeholder-banner.png)"
>
  {#if backdropSrc}
    <img
      class="backdrop-real"
      class:loaded={backdropLoaded}
      src={backdropSrc}
      alt=""
      decoding="async"
      onload={() => (backdropLoaded = true)}
      onerror={() => {
        failedBackdropSrc = backdropSrc;
        backdropLoaded = false;
      }}
    />
  {/if}
  <div class="hero-overlay"></div>

  <div class="hero-content">
    <div class="poster-container bento-card" class:skeleton={loading}>
      {#if posterSrc}
        <img
          src={posterSrc}
          alt={tv?.name || 'TV Series Poster'}
          class="detail-poster"
          class:loaded={posterLoaded}
          decoding="async"
          onload={() => (posterLoaded = true)}
          onerror={() => {
            failedPosterSrc = posterSrc;
            posterLoaded = false;
          }}
        />
      {/if}
    </div>

    <div class="hero-info">
      {#if loading}
        <div class="skeleton skeleton-tagline"></div>
        <div class="skeleton skeleton-title"></div>
        <div class="skeleton skeleton-meta"></div>
      {:else if tv}
        {#if tv.tagline}
          <div class="detail-tagline">{tv.tagline}</div>
        {/if}
        <div class="hero-title-row">
          <h1 class="detail-title">{tv.name}</h1>
          {#if onWatchTrailer}
            <button
              type="button"
              class="cui-icon-button hero-trailer-btn"
              aria-label="Watch trailer"
              title="Watch trailer"
              onclick={onWatchTrailer}
            >
              <Play size={18} fill="currentColor" aria-hidden="true" />
            </button>
          {/if}
        </div>
        <div class="detail-meta">
          {#if getYear(tv.first_air_date)}
            <span class="meta-year">{getYear(tv.first_air_date)}</span>
          {/if}
          {#if tv.vote_average > 0}
            <span class="meta-rating">
              <Star size={16} fill="currentColor" aria-hidden="true" />
              {tv.vote_average.toFixed(1)}
            </span>
          {/if}
          <span class="meta-runtime"
            >{tv.number_of_seasons}
            {tv.number_of_seasons === 1 ? 'Season' : 'Seasons'}</span
          >
          {#if tv.genres.filter((g) => g.name).length > 0}
            <span class="meta-genres"
              >{tv.genres
                .filter((g) => g.name)
                .slice(0, 3)
                .map((g) => g.name)
                .join(' / ')}</span
            >
          {/if}
        </div>
      {/if}
    </div>
  </div>
</div>

<style>
  .skeleton-bg {
    position: relative;
    overflow: hidden;
  }
  .skeleton-bg:after,
  .skeleton:after {
    content: '';
    position: absolute;
    inset: 0;
    background: linear-gradient(90deg, transparent, var(--cui-surface-hover), transparent);
    animation: shimmer 2s infinite linear;
  }
  .skeleton {
    position: relative;
    overflow: hidden;
    max-width: 100%;
    border-radius: var(--cui-radius-sm);
    background: var(--cui-surface-2);
  }
  @keyframes shimmer {
    0% {
      transform: translate(-100%);
    }
    to {
      transform: translate(100%);
    }
  }
  .skeleton-tagline {
    width: 200px;
    height: 1rem;
    margin-bottom: var(--cui-space-xs);
  }
  .skeleton-title {
    width: min(400px, 100%);
    height: 3rem;
    margin-bottom: var(--cui-space-md);
  }
  .skeleton-meta {
    width: 300px;
    height: 1.2rem;
  }
  @media (prefers-reduced-motion: reduce) {
    .skeleton-bg::after,
    .skeleton::after {
      animation: none;
    }
  }
</style>
