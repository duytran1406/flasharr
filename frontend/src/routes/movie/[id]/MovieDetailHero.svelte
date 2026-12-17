<script lang="ts">
  import type { DiscoveryItemDto } from '$lib/api/generated/DiscoveryItemDto';

  interface Props {
    item: DiscoveryItemDto | null;
    loading: boolean;
    posterLoaded?: boolean;
    backdropLoaded?: boolean;
  }

  let { item, loading, posterLoaded = $bindable(), backdropLoaded = $bindable() }: Props = $props();

  function formatYear(dateStr: string | null): string {
    if (!dateStr) return 'N/A';
    return new Date(dateStr).getFullYear().toString();
  }

  function formatScore(score: number | null): string {
    if (score === null) return 'N/A';
    return score.toFixed(1);
  }
</script>

<div
  class="detail-hero"
  class:skeleton-bg={loading}
  style="background-image: url(/images/placeholder-banner.png)"
>
  {#if item?.backdrop_path}
    <div
      class="backdrop-real"
      class:loaded={backdropLoaded}
      style={`background-image: url(/api/images/original/${item.backdrop_path})`}
    ></div>
    <img
      src={`/api/images/original/${item.backdrop_path}`}
      alt=""
      class="hidden-loader"
      onload={() => (backdropLoaded = true)}
    />
  {/if}
  <div class="hero-overlay"></div>
  <div class="hero-content">
    <div class="poster-container glass-panel" class:skeleton={loading}>
      <img
        src={item?.poster_path
          ? `/api/images/w500/${item.poster_path}`
          : '/images/placeholder-poster.svg'}
        alt={item?.title || 'Unknown Subject'}
        class="detail-poster"
        class:loaded={posterLoaded || !item?.poster_path}
        onload={() => (posterLoaded = true)}
      />
    </div>
    <div class="hero-info">
      {#if loading}
        <div class="skeleton skeleton-tagline"></div>
        <div class="skeleton skeleton-title"></div>
        <div class="skeleton skeleton-meta"></div>
      {:else if item}
        <h1 class="detail-title">{item.title}</h1>
        <div class="detail-meta">
          <span class="meta-year">{formatYear(item.release_date)}</span>
          <span class="meta-divider">•</span>
          <span class="meta-rating">
            <span class="material-icons">star</span>
            {formatScore(item.vote_average)}
          </span>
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
  .skeleton-bg::after {
    content: '';
    position: absolute;
    inset: 0;
    background: linear-gradient(90deg, transparent, var(--cui-surface-hover), transparent);
    animation: shimmer 2s infinite linear;
  }
  .skeleton {
    position: relative;
    overflow: hidden;
    border-radius: var(--cui-radius-md);
  }
  .skeleton::after {
    content: '';
    position: absolute;
    inset: 0;
    background: linear-gradient(90deg, transparent, var(--cui-surface-hover), transparent);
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
    background: linear-gradient(
      to bottom,
      color-mix(in srgb, var(--cui-surface-1) 25%, transparent),
      var(--cui-surface-1)
    );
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
    border-radius: var(--cui-radius-md);
    overflow: hidden;
    box-shadow: var(--cui-shadow-glass);
    border: 1px solid var(--cui-glass-border);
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
    transition: opacity var(--cui-duration-fast) var(--cui-ease-standard);
  }
  .detail-poster.loaded {
    opacity: 1;
  }
  .hero-info {
    flex: 1;
    padding-bottom: 1rem;
  }
  .detail-title {
    font-size: 3.5rem;
    font-weight: 800;
    margin: 0 0 1rem;
    line-height: 1.1;
    text-shadow: 0 2px 12px color-mix(in srgb, var(--cui-surface-0) 75%, transparent);
  }
  .detail-meta {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.4rem 1rem;
    font-size: 0.9rem;
    color: var(--cui-text-tertiary);
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
  }
  .meta-year {
    color: var(--cui-text-primary);
  }
  .meta-rating {
    display: flex;
    align-items: center;
    gap: 4px;
    color: var(--cui-gold);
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
    .skeleton::after,
    .detail-poster,
    .backdrop-real {
      animation: none;
      transition: none;
    }
  }
</style>
