<script lang="ts">
  import { onMount } from 'svelte';
  import { Button } from '@media-set/core-ui';
  import SearchModal from '$lib/components/search/SearchModal.svelte';
  import { pageHeader } from '$lib/stores/pageHeader.svelte';
  import type { MediaRefDto } from '$lib/api/generated/MediaRefDto';
  import type { TargetDto } from '$lib/api/generated/TargetDto';

  let title = $state('');
  let kind = $state('movie');
  let year = $state<number | undefined>();
  let season = $state(1);
  let episode = $state(1);
  let request = $state<{ media: MediaRefDto; target: TargetDto } | null>(null);

  onMount(() => {
    pageHeader.set({ kind: 'title', icon: 'manage_search', title: 'Search' });
  });

  function submit(event: SubmitEvent) {
    event.preventDefault();
    if (!title.trim()) return;
    request = {
      media: {
        type: kind === 'movie' ? 'movie' : 'series',
        title: title.trim(),
        year: year ?? null,
        tmdb: null,
        tvdb: null,
        imdb: null,
      },
      target:
        kind === 'movie'
          ? { kind: 'movie' }
          : kind === 'episode'
            ? { kind: 'episode', season, episode }
            : { kind: 'season', season },
    };
  }
</script>

<svelte:head><title>Search · Flasharr</title></svelte:head>

<div class="search-route">
  <section class="search-panel">
    <div class="search-head">
      <h1>Search</h1>
      <p>Query enabled acquisition sources directly by title, year, and release target.</p>
    </div>

    <form onsubmit={submit}>
      <label class="field">
        <span class="field-label">Title</span>
        <input
          required
          bind:value={title}
          maxlength="300"
          placeholder="e.g. Severance or Inception"
        />
      </label>

      <div class="field-grid">
        <label class="field">
          <span class="field-label">Year (optional)</span>
          <input type="number" min="1800" max="9999" bind:value={year} placeholder="2024" />
        </label>

        <label class="field">
          <span class="field-label">Target</span>
          <select bind:value={kind}>
            <option value="movie">Movie</option>
            <option value="season">Season</option>
            <option value="episode">Episode</option>
          </select>
        </label>
      </div>

      {#if kind !== 'movie'}
        <div class="field-grid">
          <label class="field">
            <span class="field-label">Season</span>
            <input required type="number" min="0" max="999" bind:value={season} />
          </label>
          {#if kind === 'episode'}
            <label class="field">
              <span class="field-label">Episode</span>
              <input required type="number" min="1" max="9999" bind:value={episode} />
            </label>
          {/if}
        </div>
      {/if}

      <div class="form-actions">
        <Button type="submit" variant="primary" icon="travel_explore">Search sources</Button>
      </div>
    </form>
  </section>
</div>

{#if request}
  <SearchModal
    open={true}
    media={request.media}
    target={request.target}
    onClose={() => (request = null)}
  />
{/if}

<style>
  .search-route {
    padding: var(--cui-space-xl) var(--cui-screen-margin);
    min-width: 0;
  }

  .search-panel {
    position: relative;
    max-width: 680px;
    padding: var(--cui-space-xl);
    background: var(--cui-glass);
    backdrop-filter: blur(12px);
    -webkit-backdrop-filter: blur(12px);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-md);
    box-shadow: var(--cui-shadow-glass);
    color: var(--cui-text-primary);
    overflow: hidden;
  }

  .search-panel::after {
    content: '';
    position: absolute;
    inset: 0;
    background-image: radial-gradient(circle, var(--cui-primary) 1px, transparent 1px);
    background-size: 8px 8px;
    opacity: 0.03;
    pointer-events: none;
    mask-image: linear-gradient(to left, black 0%, transparent 70%);
    -webkit-mask-image: linear-gradient(to left, black 0%, transparent 70%);
  }

  .search-head {
    position: relative;
    z-index: 1;
    margin-bottom: var(--cui-space-lg);
  }

  h1 {
    margin: 0 0 var(--cui-space-xs);
    font-size: var(--cui-text-2xl);
    color: var(--cui-text-primary);
  }

  p {
    margin: 0;
    max-width: 60ch;
    font-size: var(--cui-text-sm);
    color: var(--cui-text-secondary);
    line-height: 1.5;
  }

  form {
    position: relative;
    z-index: 1;
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-md);
  }

  .field-grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: var(--cui-space-md);
  }

  .field {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-xs);
    min-width: 0;
  }

  .field-label {
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-weight: 700;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--cui-text-secondary);
  }

  input,
  select {
    min-height: var(--cui-touch-min);
    padding: 0 var(--cui-space-sm);
    background: var(--cui-input-bg);
    color: var(--cui-text-primary);
    border: 1px solid var(--cui-glass-border);
    border-radius: 8px;
    font-size: var(--cui-text-sm);
    font-family: var(--cui-font-body);
    font-variant-numeric: tabular-nums;
    transition:
      border-color var(--cui-duration-fast) var(--cui-ease-standard),
      box-shadow var(--cui-duration-fast) var(--cui-ease-standard);
  }

  input::placeholder {
    color: var(--cui-text-tertiary);
  }

  input:focus,
  select:focus {
    outline: none;
    border-color: var(--cui-glass-border-active);
    box-shadow: 0 0 0 2px var(--cui-input-focus);
  }

  select option {
    background: var(--cui-surface-2);
    color: var(--cui-text-primary);
  }

  .form-actions {
    display: flex;
    justify-content: flex-start;
    padding-top: var(--cui-space-xs);
  }

  @media (max-width: 640px) {
    .search-route {
      padding: var(--cui-space-md);
    }

    .search-panel {
      padding: var(--cui-space-lg);
    }

    .field-grid {
      grid-template-columns: 1fr;
    }
  }
</style>
