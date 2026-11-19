<script lang="ts">
  import { goto } from '$app/navigation';
  import { getBackdropUrl, type TMDBMovieDetails } from '$lib/services/tmdb';

  interface Props {
    movie: TMDBMovieDetails | null;
  }

  let { movie }: Props = $props();

  function handleCollectionClick(): void {
    if (movie?.belongs_to_collection) {
      goto(`/collection/${movie.belongs_to_collection.id}`);
    }
  }
</script>

{#if movie?.belongs_to_collection}
  <div class="collection-intro">
    <button class="collection-banner glass-panel" onclick={handleCollectionClick}>
      <div
        class="banner-bg"
        style={`background-image: url(${getBackdropUrl(movie.belongs_to_collection.backdrop_path, 'w1280')})`}
      ></div>
      <div class="banner-overlay"></div>
      <div class="banner-content">
        <div class="banner-text">
          <span class="banner-tag">PART OF THE COLLECTION</span>
          <h4 class="collection-title">{movie.belongs_to_collection.name}</h4>
        </div>
        <div class="banner-view-btn">
          <span>VIEW</span>
        </div>
      </div>
    </button>
  </div>
{/if}

<style>
  .collection-intro {
    margin-bottom: 2.5rem;
  }
  .collection-banner {
    width: 100%;
    height: 120px;
    position: relative;
    display: flex;
    align-items: center;
    padding: 0 2.5rem;
    border: 1px solid rgba(255, 255, 255, 0.1);
    background: #000;
    overflow: hidden;
    cursor: pointer;
    transition: all 0.3s cubic-bezier(0.4, 0, 0.2, 1);
    text-align: left;
    clip-path: polygon(
      0% 0%,
      calc(100% - 20px) 0%,
      100% 20px,
      100% 100%,
      20px 100%,
      0% calc(100% - 20px)
    );
  }
  .collection-banner:hover {
    border-color: var(--color-primary);
    transform: translateY(-2px);
    box-shadow:
      0 10px 40px #00f3ff26,
      0 0 20px #00f3ff0d;
  }
  .banner-bg {
    position: absolute;
    inset: 0;
    background-size: cover;
    background-position: center 30%;
    opacity: 0.65;
    transition: transform 1.2s cubic-bezier(0.23, 1, 0.32, 1);
    filter: saturate(1.2) contrast(1.1);
  }
  .collection-banner:hover .banner-bg {
    transform: scale(1.1);
    opacity: 0.8;
  }
  .banner-overlay {
    position: absolute;
    inset: 0;
    background: linear-gradient(90deg, #010203fa, #010203cc 35%, #00f3ff0d);
  }
  .banner-content {
    position: relative;
    z-index: 1;
    width: 100%;
    display: flex;
    align-items: center;
    justify-content: space-between;
  }
  .banner-text {
    display: flex;
    flex-direction: column;
    gap: 0.4rem;
  }
  .banner-tag {
    font-size: 0.6rem;
    color: var(--color-primary);
    text-transform: uppercase;
    letter-spacing: 0.25em;
    font-weight: 800;
    font-family: var(--font-mono, monospace);
    opacity: 0.9;
  }
  .collection-title {
    margin: 0;
    font-size: 1.8rem;
    font-weight: 900;
    color: #fff;
    text-transform: uppercase;
    letter-spacing: 0.02em;
    text-shadow: 0 4px 12px rgba(0, 0, 0, 0.8);
  }
  .banner-view-btn {
    background: #0009;
    border: 1px solid rgba(255, 255, 255, 0.15);
    padding: 0.6rem 1.4rem;
    border-radius: 50px;
    font-size: 0.65rem;
    font-weight: 900;
    letter-spacing: 0.15em;
    color: #fff;
    transition: all 0.3s;
    -webkit-backdrop-filter: blur(10px);
    backdrop-filter: blur(10px);
  }
  .collection-banner:hover .banner-view-btn {
    background: var(--color-primary);
    color: #000;
    border-color: var(--color-primary);
    box-shadow: 0 0 20px #00f3ff66;
  }
  @media (max-width: 1024px) {
    .collection-banner {
      height: 80px;
      padding: 0 1.5rem;
    }
    .collection-title {
      font-size: 1rem;
    }
  }
</style>