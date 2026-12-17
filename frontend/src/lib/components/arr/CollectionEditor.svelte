<script lang="ts">
  import { Badge, Button } from '@media-set/core-ui';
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
    <form
      class="edit-form"
      onsubmit={(e) => {
        e.preventDefault();
        submit();
      }}
    >
      <label>
        <span>Title</span>
        <input bind:value={draftTitle} placeholder="Collection title" />
      </label>
      <label>
        <span>TMDB ID</span>
        <input class="mono-input" bind:value={draftTmdbId} placeholder="Optional numeric ID" />
      </label>
      <label>
        <span>Movie IDs (comma-separated)</span>
        <input class="mono-input" bind:value={draftMovieIds} placeholder="1, 2, 3" />
      </label>
      <div class="form-actions">
        <Button type="submit" variant="primary" size="sm" icon="check">Save</Button>
        <Button variant="ghost" size="sm" onclick={cancel}>Cancel</Button>
      </div>
    </form>
  {/if}

  <ul class="list">
    {#each collections as collection (collection.id)}
      <li>
        <div class="row-main">
          <strong>{collection.title}</strong>
          <div class="meta-row">
            {#if collection.tmdb_id !== null}
              <Badge variant="purple" size="xs">TMDB {collection.tmdb_id}</Badge>
            {/if}
            <span class="meta">
              {collection.movie_ids.length} movie{collection.movie_ids.length === 1 ? '' : 's'}
            </span>
          </div>
        </div>
        <Button variant="ghost" size="sm" icon="edit" onclick={() => startEdit(collection)}>
          Edit
        </Button>
      </li>
    {/each}
    {#if collections.length === 0}
      <li class="empty">No collections configured.</li>
    {/if}
  </ul>
</section>

<style>
  .panel {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-sm);
  }
  h3 {
    margin: 0;
    font-family: var(--cui-font-heading);
    font-size: var(--cui-text-base);
    color: var(--cui-text-primary);
  }
  .edit-form {
    display: grid;
    gap: var(--cui-space-sm);
    padding: var(--cui-space-md);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-sm);
    background: var(--cui-glass-heavy);
  }
  .edit-form label {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-xxs);
  }
  .edit-form label span {
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-weight: 700;
    color: var(--cui-text-secondary);
    text-transform: uppercase;
    letter-spacing: 0.08em;
  }
  .edit-form input {
    min-height: var(--cui-touch-min);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-sm);
    background: var(--cui-input-bg);
    color: var(--cui-text-primary);
    padding: 0.55rem 0.75rem;
    font-family: var(--cui-font-body);
    font-size: var(--cui-text-sm);
    transition: border-color var(--cui-duration-fast) var(--cui-ease-standard);
  }
  .edit-form input.mono-input {
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
  }
  .edit-form input:focus {
    border-color: var(--cui-glass-border-active);
    box-shadow: var(--cui-glow-primary);
    outline: none;
  }
  ul {
    list-style: none;
    padding: 0;
    margin: 0;
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-xs);
  }
  li {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: var(--cui-space-sm);
    padding: var(--cui-space-sm) var(--cui-space-md);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-sm);
    background: var(--cui-glass);
    color: var(--cui-text-primary);
  }
  li.empty {
    justify-content: center;
    color: var(--cui-text-tertiary);
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
  }
  .row-main {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-xxs);
    min-width: 0;
  }
  .meta-row {
    display: flex;
    align-items: center;
    gap: var(--cui-space-xs);
    flex-wrap: wrap;
  }
  .meta {
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    color: var(--cui-text-secondary);
    font-size: var(--cui-text-xs);
  }
  .form-actions {
    display: flex;
    gap: var(--cui-space-xs);
  }
</style>
