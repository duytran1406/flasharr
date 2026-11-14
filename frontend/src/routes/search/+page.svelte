<script lang="ts">
  import SearchModal from '$lib/components/search/SearchModal.svelte';
  import type { MediaRefDto } from '$lib/api/generated/MediaRefDto';
  import type { TargetDto } from '$lib/api/generated/TargetDto';
  let title = $state('');
  let kind = $state('movie');
  let year = $state<number | undefined>();
  let season = $state(1);
  let episode = $state(1);
  let request = $state<{ media: MediaRefDto; target: TargetDto } | null>(null);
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
<section>
  <h1>Search</h1>
  <p>Search by title while discovery is unavailable. Results come from enabled sources.</p>
  <form onsubmit={submit}>
    <label>Title <input required bind:value={title} maxlength="300" /></label>
    <label>Year (optional) <input type="number" min="1800" max="9999" bind:value={year} /></label>
    <label
      >Target <select bind:value={kind}
        ><option value="movie">Movie</option><option value="season">Season</option><option
          value="episode">Episode</option
        ></select
      ></label
    >
    {#if kind !== 'movie'}<label
        >Season <input required type="number" min="0" max="999" bind:value={season} /></label
      >{/if}
    {#if kind === 'episode'}<label
        >Episode <input required type="number" min="1" max="9999" bind:value={episode} /></label
      >{/if}
    <button type="submit">Search sources</button>
  </form>
</section>
{#if request}<SearchModal
    open={true}
    media={request.media}
    target={request.target}
    onClose={() => (request = null)}
  />{/if}

<style>
  section {
    max-width: 640px;
    padding: 24px 16px;
    color: var(--cui-text-primary);
  }
  p {
    color: var(--cui-text-secondary);
  }
  form,
  label {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  form {
    gap: 16px;
  }
  input,
  select,
  button {
    padding: 12px;
    background: var(--cui-surface-2);
    color: var(--cui-text-primary);
    border: 1px solid var(--cui-glass-border);
  }
  button {
    color: var(--cui-surface-0);
    background: var(--cui-primary);
    cursor: pointer;
  }
</style>
