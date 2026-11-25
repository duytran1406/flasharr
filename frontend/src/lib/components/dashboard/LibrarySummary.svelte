<script lang="ts">
  import { resolve } from '$app/paths';
  import { home } from '$lib/stores/home.svelte';
  import { countUp, animateRing } from '$lib/animations';

  let state = $derived(home.library);
  let data = $derived(state.data);

  let movieCoverage = $derived(
    data && data.movieCount > 0 ? Math.round((data.moviesWithFiles / data.movieCount) * 100) : 0,
  );

  let episodeCoverage = $derived(
    data && data.episodeCount > 0
      ? Math.round((data.episodesWithFiles / data.episodeCount) * 100)
      : 0,
  );

  let avgCoverage = $derived(Math.round((movieCoverage + episodeCoverage) / 2));
</script>

<a href={resolve('/library')} class="status-card-v5 card-library">
  <div class="sc-head">
    <span class="material-icons sc-icon">video_library</span>
    <span class="sc-label">LIBRARY SUMMARY</span>
  </div>
  <div class="sc-banner purple-banner">
    <div class="banner-dots"></div>
    {#if state.loading}
      <div class="sc-loading">
        <div class="pulse-ring"></div>
      </div>
    {:else if data}
      <div class="library-stats-row">
        <div class="library-stat">
          <span class="stat-value" use:countUp={data.movieCount}>{data.movieCount}</span>
          <span class="stat-label">MOVIES</span>
        </div>
        <div class="library-stat">
          <span class="stat-value" use:countUp={data.episodeCount}>{data.episodeCount}</span>
          <span class="stat-label">EPISODES</span>
        </div>
        <div class="coverage-ring">
          <svg viewBox="0 0 48 48" class="ring-svg">
            <circle cx="24" cy="24" r="20" class="ring-track" />
            <circle
              cx="24"
              cy="24"
              r="20"
              class="ring-fill"
              use:animateRing={{ progress: avgCoverage }}
            />
          </svg>
          <div class="ring-text">
            <span class="ring-value">{avgCoverage}</span>
            <span class="ring-pct">%</span>
          </div>
        </div>
      </div>
    {:else}
      <div class="sc-disconnected">
        <span class="material-icons">cloud_off</span>
        <span>DISCONNECTED</span>
      </div>
    {/if}
  </div>
</a>

<style>
  .status-card-v5 {
    position: relative;
    display: flex;
    flex-direction: column;
    background: var(--cui-glass, rgba(8, 10, 15, 0.8));
    backdrop-filter: blur(24px);
    -webkit-backdrop-filter: blur(24px);
    border: 1px solid
      color-mix(in srgb, var(--card-accent, rgba(255, 255, 255, 0.08)) 30%, transparent);
    border-radius: var(--cui-radius-md, 12px);
    overflow: hidden;
    text-decoration: none;
    color: inherit;
    transition:
      transform 250ms cubic-bezier(0.16, 1, 0.3, 1),
      border-color 250ms,
      box-shadow 350ms;
    box-shadow: var(--cui-shadow-glass, 0 4px 24px rgba(0, 0, 0, 0.4));
  }

  .status-card-v5:hover {
    transform: translateY(-3px);
    border-color: color-mix(in srgb, var(--card-accent) 80%, transparent);
    box-shadow:
      0 0 0 1px color-mix(in srgb, var(--card-accent) 40%, transparent),
      0 8px 32px rgba(0, 0, 0, 0.5),
      0 0 28px color-mix(in srgb, var(--card-accent) 25%, transparent);
  }

  .card-library {
    --card-accent: var(--cui-accent);
  }

  .sc-head {
    display: flex;
    align-items: center;
    gap: 0.55rem;
    padding: 0.55rem 0.85rem;
    flex-shrink: 0;
    position: relative;
    z-index: 2;
    border-bottom: 1px solid var(--cui-glass-border);
    background: var(--cui-surface-hover);
  }

  .sc-icon {
    font-size: 1rem;
    color: var(--card-accent);
    filter: drop-shadow(0 0 6px var(--card-accent));
  }

  .sc-label {
    font-size: 0.58rem;
    font-weight: 900;
    letter-spacing: 0.16em;
    color: var(--cui-text-tertiary);
    font-family: var(--cui-font-mono, monospace);
  }

  .sc-banner {
    position: relative;
    display: flex;
    flex-direction: column;
    justify-content: flex-end;
    padding: 0.75rem 0.9rem;
    gap: 0.5rem;
    flex: 1;
    min-height: 80px;
  }

  .banner-dots {
    position: absolute;
    inset: 0;
    background-image: radial-gradient(var(--cui-primary) 1px, transparent 1px);
    background-size: 6px 6px;
    pointer-events: none;
  }

  .sc-banner::before {
    content: '';
    position: absolute;
    top: 0;
    left: 8%;
    right: 8%;
    height: 1px;
    background: var(--card-accent);
    opacity: 0.25;
  }

  .purple-banner {
    background: linear-gradient(
      160deg,
      color-mix(in srgb, var(--cui-accent) 22%, transparent) 0%,
      color-mix(in srgb, var(--cui-accent) 8%, transparent) 55%,
      transparent 100%
    );
  }

  .sc-loading {
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 1rem;
  }

  .pulse-ring {
    width: 24px;
    height: 24px;
    border: 2px solid color-mix(in srgb, var(--cui-accent) 30%, transparent);
    border-top-color: var(--card-accent);
    border-radius: 50%;
    animation: spin 0.8s linear infinite;
  }

  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }

  .sc-disconnected {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    color: var(--cui-text-secondary);
    font-size: 0.7rem;
    font-weight: 700;
    letter-spacing: 0.08em;
    font-family: var(--cui-font-mono, monospace);
    opacity: 0.5;
  }

  .library-stats-row {
    display: flex;
    align-items: center;
    gap: 0.75rem;
  }

  .library-stat {
    display: flex;
    flex-direction: column;
    gap: 0.1rem;
  }

  .stat-value {
    font-size: 1.35rem;
    font-weight: 800;
    color: var(--cui-text-primary);
    font-family: var(--cui-font-mono, monospace);
    letter-spacing: 0.05em;
    line-height: 1;
  }

  .stat-label {
    font-size: 0.5rem;
    font-weight: 700;
    color: var(--cui-text-secondary);
    letter-spacing: 0.08em;
  }

  .coverage-ring {
    position: relative;
    width: 48px;
    height: 48px;
    margin-left: auto;
    flex-shrink: 0;
  }

  .ring-svg {
    width: 100%;
    height: 100%;
    transform: rotate(-90deg);
  }

  .ring-track {
    fill: none;
    stroke: var(--cui-glass-border);
    stroke-width: 3;
  }

  .ring-fill {
    fill: none;
    stroke: var(--card-accent);
    stroke-width: 3;
    stroke-linecap: round;
    stroke-dasharray: 125.6;
    transition: stroke-dashoffset 0.6s cubic-bezier(0.16, 1, 0.3, 1);
    filter: drop-shadow(0 0 4px var(--card-accent));
  }

  .ring-text {
    position: absolute;
    inset: 0;
    display: flex;
    align-items: center;
    justify-content: center;
  }

  .ring-value {
    font-size: 0.85rem;
    font-weight: 900;
    color: var(--card-accent);
    font-family: var(--cui-font-mono, monospace);
    line-height: 1;
  }

  .ring-pct {
    font-size: 0.45rem;
    font-weight: 700;
    color: var(--card-accent);
    opacity: 0.7;
    margin-top: 0.1rem;
  }
</style>
