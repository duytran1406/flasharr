<script lang="ts">
  import { resolve } from '$app/paths';
  import { home } from '$lib/stores/home.svelte';
  import Carousel3D from '$lib/components/Carousel3D.svelte';
  import { Badge } from '@media-set/core-ui';

  let trending = $derived(home.trending);
  let items = $derived(trending.items);

  function backdropUrl(path: string | null | undefined): string {
    if (!path) return '';
    const clean = path.replace(/^\//, '');
    return `/api/images/w780/${clean}`;
  }

  function resolveItemHref(item: {
    media_type: string;
    tmdb_id: number | null;
  }): '/movie/[id]' | '/tv/[id]' {
    return item.media_type === 'series' ? '/tv/[id]' : '/movie/[id]';
  }

  function itemId(item: { tmdb_id: number | null }): { id: string } {
    return { id: String(item.tmdb_id ?? 0) };
  }
</script>

<section class="hero-section">
  <div class="hero-header">
    <span class="material-icons hero-icon">local_fire_department</span>
    <h3>TRENDING</h3>
    <a href={resolve('/discover')} class="view-all">
      Explore More
      <span class="material-icons">arrow_forward</span>
    </a>
  </div>

  <div class="carousel-viewport">
    {#if trending.loading}
      <div class="hero-skeleton">
        <div class="shimmer"></div>
      </div>
    {:else if items.length > 0}
      <Carousel3D {items} height={180} width={600} space={320}>
        {#snippet children(item)}
          <a
            href={resolve(resolveItemHref(item), itemId(item))}
            class="banner-card"
            style="background-image: url('{backdropUrl(item.backdrop_path)}')"
          >
            <div class="banner-overlay">
              <div class="overlay-main">
                <div class="title-row">
                  <h3 class="banner-title">{item.title}</h3>
                  <span class="banner-year">{item.release_date?.substring(0, 4) || ''}</span>
                </div>
                <div class="banner-stats">
                  {#if item.vote_average}
                    <div class="stat-rating">
                      <span class="material-icons">star</span>
                      <span>{item.vote_average.toFixed(1)}</span>
                    </div>
                  {/if}
                  <Badge
                    variant="default"
                    size="xs"
                    noDot
                    class="border-[var(--cui-glass-border)] text-[var(--cui-text-secondary)] font-semibold tracking-wide"
                  >
                    {item.media_type?.toUpperCase() || 'MOVIE'}
                  </Badge>
                </div>
              </div>
              {#if item.overview}
                <div class="overlay-expand">
                  <p class="expand-overview">{item.overview}</p>
                </div>
              {/if}
            </div>
          </a>
        {/snippet}
      </Carousel3D>
    {:else}
      <div class="hero-empty">
        <span class="material-icons">movie_filter</span>
        <p>No trending content</p>
      </div>
    {/if}
  </div>
</section>

<style>
  .hero-section {
    flex: 0 0 auto;
    min-height: 320px;
    display: flex;
    flex-direction: column;
    position: relative;
    overflow: hidden;
  }

  .carousel-viewport {
    flex: 1;
    overflow: hidden;
    position: relative;
    padding-top: 3.5%;
    mask-image: linear-gradient(to right, transparent, black 5%, black 95%, transparent);
  }

  .hero-header {
    display: flex;
    align-items: center;
    gap: var(--cui-space-sm, 0.5rem);
    margin-bottom: 0.75rem;
    padding: 0 0.5rem;
  }

  .hero-icon {
    color: var(--cui-gold);
    font-size: 1.25rem;
  }

  .hero-header h3 {
    margin: 0;
    font-size: 0.8rem;
    font-weight: 800;
    letter-spacing: 0.1em;
    color: var(--cui-text-primary);
  }

  .view-all {
    margin-left: auto;
    display: flex;
    align-items: center;
    gap: 0.25rem;
    font-size: 0.7rem;
    font-weight: 600;
    color: var(--cui-text-secondary);
    text-decoration: none;
    transition: color 0.2s;
  }

  .view-all:hover {
    color: var(--cui-primary);
  }

  .view-all .material-icons {
    font-size: 14px;
    color: inherit;
  }

  .hero-skeleton {
    flex: 1;
    background: var(--cui-glass, var(--cui-glass-border));
    border-radius: var(--cui-radius-md, 12px);
    position: relative;
    overflow: hidden;
  }

  .hero-skeleton .shimmer {
    position: absolute;
    inset: 0;
    background: linear-gradient(90deg, transparent, var(--cui-glass-border), transparent);
    animation: shimmer 1.5s infinite;
  }

  @keyframes shimmer {
    0% {
      transform: translateX(-100%);
    }
    100% {
      transform: translateX(100%);
    }
  }

  .hero-empty {
    flex: 1;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    color: var(--cui-text-secondary);
    opacity: 0.5;
  }

  .hero-empty .material-icons {
    font-size: 48px;
    margin-bottom: 0.5rem;
  }

  .banner-card {
    display: block;
    width: 100%;
    height: 100%;
    border-radius: var(--cui-radius-md, 12px);
    background-size: cover;
    background-position: center;
    position: relative;
    overflow: hidden;
    text-decoration: none;
    transition:
      transform 0.3s,
      box-shadow 0.3s;
  }

  .banner-card:hover {
    transform: scale(1.02);
    box-shadow: 0 8px 32px color-mix(in srgb, var(--cui-primary) 30%, transparent);
  }

  .banner-overlay {
    position: absolute;
    inset: 0;
    display: flex;
    flex-direction: column;
    justify-content: flex-end;
    padding: 1rem;
    background: linear-gradient(
      to top,
      rgba(0, 0, 0, 0.95) 0%,
      rgba(0, 0, 0, 0.6) 30%,
      rgba(0, 0, 0, 0.2) 60%,
      transparent 100%
    );
    border-radius: inherit;
    transition: all 0.4s cubic-bezier(0.4, 0, 0.2, 1);
  }

  .banner-card:hover .banner-overlay {
    background: linear-gradient(
      to top,
      rgba(0, 0, 0, 0.98) 0%,
      rgba(0, 0, 0, 0.8) 50%,
      rgba(0, 0, 0, 0.4) 100%
    );
  }

  .title-row {
    display: flex;
    justify-content: space-between;
    align-items: flex-start;
    gap: 0.75rem;
    margin-bottom: 0.5rem;
  }

  .banner-title {
    margin: 0;
    font-size: 1rem;
    font-weight: 800;
    color: var(--cui-text-primary);
    line-height: 1.2;
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
    text-shadow: 0 2px 4px rgba(0, 0, 0, 0.5);
  }

  .banner-year {
    font-size: 0.8rem;
    font-weight: 700;
    color: var(--cui-primary, #00f3ff);
    font-family: var(--cui-font-mono, monospace);
    opacity: 0.9;
    flex-shrink: 0;
  }

  .banner-stats {
    display: flex;
    align-items: center;
    gap: 0.75rem;
  }

  .stat-rating {
    display: flex;
    align-items: center;
    gap: 0.25rem;
    font-size: 0.75rem;
    font-weight: 600;
    color: var(--cui-gold);
  }

  .stat-rating .material-icons {
    font-size: 14px;
  }

  .overlay-expand {
    max-height: 0;
    overflow: hidden;
    opacity: 0;
    transition: all 0.4s cubic-bezier(0.4, 0, 0.2, 1);
  }

  .banner-card:hover .overlay-expand {
    max-height: 100px;
    opacity: 1;
    margin-top: 0.75rem;
  }

  .expand-overview {
    margin: 0;
    font-size: 0.75rem;
    line-height: 1.5;
    color: var(--cui-text-secondary);
    display: -webkit-box;
    -webkit-line-clamp: 3;
    line-clamp: 3;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }
</style>
