<script lang="ts">
  import { getBackdropUrl, getPosterUrl, getYear, type TMDBMovieDetails } from '$lib/services/tmdb';

  interface Props {
    movie: TMDBMovieDetails | null;
    loading: boolean;
    posterLoaded?: boolean;
    backdropLoaded?: boolean;
  }

  let { movie, loading, posterLoaded = $bindable(), backdropLoaded = $bindable() }: Props = $props();

  function formatRuntime(mins: number): string {
    if (!mins) return 'N/A';
    const hrs = Math.floor(mins / 60);
    const m = mins % 60;
    return hrs > 0 ? `${hrs}h ${m}m` : `${m}m`;
  }
</script>

<div
  class="detail-hero"
  class:skeleton-bg={loading}
  style="background-image: url(/images/placeholder-banner.png)"
>
  {#if movie?.backdrop_path}
    <div
      class="backdrop-real"
      class:loaded={backdropLoaded}
      style={`background-image: url(${getBackdropUrl(movie.backdrop_path, 'original')})`}
    ></div>
    <img
      src={getBackdropUrl(movie.backdrop_path, 'original')}
      alt=""
      class="hidden-loader"
      onload={() => (backdropLoaded = true)}
    />
  {/if}
  <div class="hero-overlay"></div>
  <div class="hero-content">
    <div class="poster-container glass-panel" class:skeleton={loading}>
      <img
        src={movie?.poster_path ? getPosterUrl(movie.poster_path, 'w500') : '/images/placeholder-poster.svg'}
        alt={movie?.title || 'Unknown Subject'}
        class="detail-poster"
        class:loaded={posterLoaded || !movie?.poster_path}
        onload={() => (posterLoaded = true)}
      />
    </div>
    <div class="hero-info">
      {#if loading}
        <div class="skeleton skeleton-tagline"></div>
        <div class="skeleton skeleton-title"></div>
        <div class="skeleton skeleton-meta"></div>
      {:else}
        {#if movie?.tagline}
          <div class="detail-tagline">{movie.tagline}</div>
        {:else if !movie}
          <div class="detail-tagline">SUBJECT_CLASSIFIED: PENDING_RELEASE</div>
        {/if}
        <h1 class="detail-title">{movie?.title || 'Unknown Subject'}</h1>
        <div class="detail-meta">
          {#if movie}
            <span class="meta-year">{getYear(movie.release_date)}</span>
            <span class="meta-divider">•</span>
            <span class="meta-rating">
              <span class="material-icons">star</span>
              {movie.vote_average.toFixed(1)}
            </span>
            <span class="meta-divider">•</span>
            <span class="meta-runtime">{formatRuntime(movie.runtime)}</span>
            <span class="meta-divider">•</span>
            <span class="meta-genres">
              {movie.genres
                .slice(0, 3)
                .map((g) => g.name)
                .join(' / ')}
            </span>
          {:else}
            <span class="meta-year">YYYY-MM-DD</span>
            <span class="meta-divider">•</span>
            <span class="meta-rating">SECURE_LEVEL: OMEGA</span>
          {/if}
        </div>
      {/if}
    </div>
  </div>
</div>

<style>
  .detail-hero {
    height: 450px;
    background-size: cover;
    background-position: center;
    position: relative;
    display: flex;
    align-items: flex-end;
    padding: 0 2rem 3rem;
  }
  .skeleton-bg {
    position: relative;
    overflow: hidden;
  }
  .skeleton-bg:after {
    content: '';
    position: absolute;
    inset: 0;
    background: linear-gradient(90deg, transparent, rgba(255, 255, 255, 0.05), transparent);
    animation: shimmer 2s infinite linear;
  }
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
  .skeleton-tagline {
    width: 200px;
    height: 1rem;
    margin-bottom: 0.5rem;
  }
  .skeleton-title {
    width: 400px;
    height: 3.5rem;
    margin-bottom: 1rem;
  }
  .skeleton-meta {
    width: 300px;
    height: 1.2rem;
  }
  .backdrop-real {
    position: absolute;
    inset: 0;
    background-size: cover;
    background-position: center;
    opacity: 0;
    transition: opacity 0.15s ease-in-out;
  }
  .backdrop-real.loaded {
    opacity: 1;
  }
  .hidden-loader {
    display: none;
  }
  .hero-overlay {
    position: absolute;
    inset: 0;
    background: linear-gradient(to bottom, #0f172a33, #0f172a);
  }
  .hero-content {
    position: relative;
    z-index: 1;
    display: flex;
    gap: 2.5rem;
    align-items: flex-end;
    width: 100%;
    max-width: 1400px;
    margin: 0 auto;
  }
  .poster-container {
    width: 220px;
    aspect-ratio: 2/3;
    border-radius: 12px;
    overflow: hidden;
    box-shadow: 0 20px 50px #000c;
    border: 1px solid rgba(255, 255, 255, 0.1);
    flex-shrink: 0;
    background-image: url(/images/placeholder-poster.svg);
    background-size: cover;
    background-position: center;
  }
  .detail-poster {
    width: 100%;
    height: 100%;
    object-fit: cover;
    opacity: 0;
    transition: opacity 0.15s ease-in-out;
  }
  .detail-poster.loaded {
    opacity: 1;
  }
  .hero-info {
    flex: 1;
    padding-bottom: 1rem;
  }
  .detail-tagline {
    font-size: 0.85rem;
    font-weight: 800;
    color: var(--color-primary);
    text-transform: uppercase;
    letter-spacing: 0.25rem;
    margin-bottom: 0.5rem;
    font-family: var(--font-mono);
  }
  .detail-title {
    font-size: 3.5rem;
    font-weight: 800;
    margin: 0 0 1rem;
    line-height: 1.1;
    text-shadow: 0 2px 10px rgba(0, 0, 0, 0.5);
  }
  .detail-meta {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.4rem 1rem;
    font-size: 0.9rem;
    color: var(--text-muted);
    font-family: var(--font-mono);
  }
  .meta-year {
    color: var(--text-primary);
  }
  .meta-rating {
    display: flex;
    align-items: center;
    gap: 4px;
    color: gold;
  }
  .meta-rating .material-icons {
    font-size: 16px;
  }
  @media (max-width: 1024px) {
    .hero-content {
      gap: 1.5rem;
    }
    .poster-container {
      width: 160px;
    }
    .detail-title {
      font-size: 2.5rem;
    }
  }
  @media (max-width: 768px) {
    .detail-hero {
      height: 350px;
      padding: 0 1rem 2rem;
    }
    .poster-container {
      display: none;
    }
    .detail-title {
      font-size: 2rem;
    }
    .detail-meta {
      gap: 0.35rem 0.65rem;
    }
    .meta-divider {
      display: none;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .skeleton:after,
    .detail-poster,
    .backdrop-real {
      animation: none;
      transition: none;
    }
  }
</style>