<script lang="ts">
  import type { CollectionDto } from '$lib/api/generated/CollectionDto';

  interface Props {
    collections: CollectionDto[];
    onSave: (collection: CollectionDto) => void;
  }

  let { collections, onSave }: Props = $props();

  let editingId = $state<number | null>(null);
  let draftTitle = $state('');
  let draftTmdbId = $state('');
  let draftMovieIds = $state('');

  function startEdit(collection: CollectionDto): void {
    editingId = collection.id;
    draftTitle = collection.title;
    draftTmdbId = collection.tmdb_id !== null ? String(collection.tmdb_id) : '';
    draftMovieIds = collection.movie_ids.join(', ');
  }

  function cancel(): void {
    editingId = null;
    draftTitle = '';
    draftTmdbId = '';
    draftMovieIds = '';
  }

  function submit(): void {
    if (editingId === null || !draftTitle.trim()) return;
    const tmdb_id = draftTmdbId ? parseInt(draftTmdbId, 10) : null;
    const movie_ids = draftMovieIds
      .split(',')
      .map((s) => parseInt(s.trim(), 10))
      .filter((n) => !Number.isNaN(n));
    onSave({
      id: editingId,
      title: draftTitle.trim(),
      tmdb_id: Number.isNaN(tmdb_id) ? null : tmdb_id,
      movie_ids,
    });
    cancel();
  }
</script>

<section class="panel">
  <header>
    <h3>Collections</h3>
  </header>

  {#if editingId !== null}
    <form class="edit-form" onsubmit={(e) => { e.preventDefault(); submit(); }}>
      <label>
        Title
        <input bind:value={draftTitle} placeholder="Collection title" />
      </label>
      <label>
        TMDB ID
        <input bind:value={draftTmdbId} placeholder="optional" />
      </label>
      <label>
        Movie IDs (comma-separated)
        <input bind:value={draftMovieIds} placeholder="1, 2, 3" />
      </label>
      <div class="form-actions">
        <button type="submit">Save</button>
        <button type="button" onclick={cancel}>Cancel</button>
      </div>
    </form>
  {/if}

  <ul class="list">
    {#each collections as collection (collection.id)}
      <li>
        <div class="row-main">
          <strong>{collection.title}</strong>
          <span class="meta">
            {#if collection.tmdb_id !== null}TMDB {collection.tmdb_id} · {/if}
            {collection.movie_ids.length} movie{collection.movie_ids.length === 1 ? '' : 's'}
          </span>
        </div>
        <button onclick={() => startEdit(collection)}>Edit</button>
      </li>
    {/each}
    {#if collections.length === 0}
      <li class="empty">No collections.</li>
    {/if}
  </ul>
</section>

<style>
  .panel {
    display: flex;
    flex-direction: column;
    gap: 0.75rem;
  }
  h3 {
    margin: 0;
    font-size: 1rem;
    color: var(--cui-text-primary);
  }
  .edit-form {
    display: grid;
    gap: 0.75rem;
    padding: 0.75rem;
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-sm);
    background: var(--cui-glass-heavy);
  }
  .edit-form label {
    display: flex;
    flex-direction: column;
    gap: 0.3rem;
    font-size: 0.78rem;
    color: var(--cui-text-secondary);
    text-transform: uppercase;
    letter-spacing: 0.04em;
  }
  .edit-form input {
    min-height: var(--cui-touch-min);
    border: 1px solid var(--cui-input-border);
    border-radius: var(--cui-radius-sm);
    background: var(--cui-input-bg);
    color: var(--cui-text-primary);
    padding: 0.55rem 0.75rem;
    font: inherit;
    text-transform: none;
    letter-spacing: normal;
  }
  ul {
    list-style: none;
    padding: 0;
    margin: 0;
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
  }
  li {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 0.75rem;
    padding: 0.5rem 0.75rem;
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-sm);
    background: var(--cui-glass-light);
  }
  li.empty {
    justify-content: center;
    color: var(--cui-text-secondary);
    font-style: italic;
  }
  .row-main {
    display: flex;
    flex-direction: column;
    gap: 0.15rem;
    min-width: 0;
  }
  .meta {
    color: var(--cui-text-secondary);
    font-size: 0.8rem;
  }
  button {
    min-height: var(--cui-touch-min);
    padding: 0.25rem 0.6rem;
    border: 1px solid var(--cui-input-border);
    border-radius: var(--cui-radius-sm);
    background: var(--cui-input-bg);
    color: var(--cui-text-primary);
    cursor: pointer;
    font: inherit;
    flex-shrink: 0;
  }
  .form-actions {
    display: flex;
    gap: 0.5rem;
  }
</style>
