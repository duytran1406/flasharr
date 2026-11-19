<script lang="ts">
  import {
    UNIFIED_GENRES,
    type DiscoverKind,
    type UnifiedGenre,
  } from '$lib/stores/discover.svelte';

  interface Props {
    selected: UnifiedGenre[];
    kind: DiscoverKind;
    ontoggle: (genre: UnifiedGenre) => void;
  }

  let { selected, kind, ontoggle }: Props = $props();

  function isAvailable(g: UnifiedGenre): boolean {
    return kind === 'movie' ? g.movieId !== null : g.tvId !== null;
  }

  function isSelected(g: UnifiedGenre): boolean {
    return selected.some((s) => s.name === g.name);
  }

  const visibleGenres = $derived(UNIFIED_GENRES.filter(isAvailable));
  const activeCount = $derived(selected.length);
</script>

<div class="genre-filter">
  <div class="genre-header">
    <span class="material-icons" aria-hidden="true">category</span>
    <span class="genre-label">Genres{activeCount > 0 ? ` · ${activeCount}` : ''}</span>
  </div>
  <div class="genre-chips" role="group" aria-label="Genres">
    {#each visibleGenres as g (g.name)}
      <button
        type="button"
        class="chip"
        class:selected={isSelected(g)}
        aria-pressed={isSelected(g)}
        onclick={() => ontoggle(g)}
      >
        {g.name}
      </button>
    {/each}
  </div>
</div>

<style>
  .genre-filter {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-sm, 10px);
  }
  .genre-header {
    display: inline-flex;
    align-items: center;
    gap: var(--cui-space-xs, 6px);
    color: var(--cui-text-secondary, #9ca3af);
    font-size: var(--cui-text-xs, 0.75rem);
    font-weight: 600;
    letter-spacing: 0.08em;
    text-transform: uppercase;
  }
  .material-icons {
    font-size: 1rem;
  }
  .genre-chips {
    display: flex;
    flex-wrap: wrap;
    gap: var(--cui-space-xs, 6px);
  }
  .chip {
    padding: 0.35rem 0.75rem;
    background: var(--cui-surface-elevated, #111827);
    border: 1px solid var(--cui-border-subtle, rgba(255, 255, 255, 0.06));
    border-radius: var(--cui-radius-full, 999px);
    color: var(--cui-text-secondary, #9ca3af);
    font-size: var(--cui-text-xs, 0.75rem);
    font-weight: 500;
    cursor: pointer;
    transition: all var(--cui-duration-fast, 120ms) ease;
  }
  .chip:hover {
    color: var(--cui-text-primary, #fff);
    border-color: var(--cui-border-default, rgba(255, 255, 255, 0.12));
  }
  .chip.selected {
    background: var(--cui-surface-focus, rgba(139, 92, 246, 0.18));
    border-color: var(--cui-primary, #a78bfa);
    color: var(--cui-primary, #a78bfa);
  }
</style>
