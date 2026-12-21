<script lang="ts">
  import { Check, FolderHeart, Pencil, TriangleAlert, X } from 'lucide-svelte';
  /**
   * TMDB Franchise Collections Summary Card + Modal (`CollectionEditor.svelte`).
   * Concise summary tile on `/arr/settings` that opens the full franchise collections
   * inspector & editor inside `@media-set/core-ui` `<Modal>`.
   */
  import { resolve } from '$app/paths';
  import { Badge, Button, Modal } from '@media-set/core-ui';
  import type { CollectionDto } from '$lib/api/generated/CollectionDto';

  interface Props {
    collections: CollectionDto[];
    onSave: (collection: CollectionDto) => Promise<void> | void;
  }

  let { collections, onSave }: Props = $props();

  let modalOpen = $state(false);
  let editingId = $state<number | null>(null);
  let draftTitle = $state('');
  let draftTmdbId = $state('');
  let draftMovieIds = $state('');
  let saving = $state(false);
  let errorMsg = $state('');

  const previewCollections = $derived(collections.slice(0, 3));

  function startEdit(collection: CollectionDto): void {
    editingId = collection.id;
    draftTitle = collection.title;
    draftTmdbId = collection.tmdb_id !== null ? String(collection.tmdb_id) : '';
    draftMovieIds = collection.movie_ids.join(', ');
    errorMsg = '';
    modalOpen = true;
  }

  function cancel(): void {
    editingId = null;
    errorMsg = '';
  }

  async function submit(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    if (editingId === null || !draftTitle.trim()) {
      errorMsg = 'Collection title is required.';
      return;
    }
    const parsedTmdb = draftTmdbId.trim() ? Number.parseInt(draftTmdbId.trim(), 10) : null;
    const movieIds = draftMovieIds
      .split(',')
      .map((s) => Number.parseInt(s.trim(), 10))
      .filter((n) => Number.isFinite(n));
    saving = true;
    errorMsg = '';
    try {
      await onSave({
        id: editingId,
        title: draftTitle.trim(),
        tmdb_id: parsedTmdb !== null && Number.isFinite(parsedTmdb) ? parsedTmdb : null,
        movie_ids: movieIds,
      });
      editingId = null;
    } catch (err) {
      errorMsg = err instanceof Error ? err.message : 'Could not update collection.';
    } finally {
      saving = false;
    }
  }
</script>

<article class="summary-tile" aria-labelledby="collections-heading">
  <div class="tile-halftone" aria-hidden="true"></div>

  <header class="tile-head">
    <div class="tile-title-row">
      <span class="tile-icon"><FolderHeart size={18} aria-hidden="true" /></span>
      <h3 id="collections-heading">Franchise Collections</h3>
    </div>
    <Badge variant="purple" size="xs" text={`${collections.length} SAGAS`} />
  </header>

  <div class="tile-body">
    <p class="tile-desc">
      Groups movies by TMDB franchise and powers Discover's <strong>Finish the Collection</strong>
      shelf.
    </p>

    {#if collections.length === 0}
      <div class="tile-empty">
        <span>Auto-populates as franchise movies are added or scanned.</span>
      </div>
    {:else}
      <ul class="compact-list" aria-label="Tracked franchise collections">
        {#each previewCollections as col (col.id)}
          <li class="compact-row">
            <span class="row-name" title={col.title}>{col.title}</span>
            <span class="col-count">{col.movie_ids.length} movies</span>
          </li>
        {/each}
      </ul>
    {/if}
  </div>

  <footer class="tile-footer">
    <Button variant="ghost" size="sm" onclick={() => (modalOpen = true)}
      ><FolderHeart size={16} aria-hidden="true" />
      Manage Collections
    </Button>
  </footer>
</article>

<Modal
  open={modalOpen}
  onClose={() => {
    if (!saving) {
      modalOpen = false;
      editingId = null;
    }
  }}
  maxWidth="620px"
  accent="var(--cui-accent)"
  ariaLabel="Manage TMDB Franchise Collections"
>
  {#snippet header()}
    <div class="modal-head-wrap">
      <div>
        <div class="modal-title-line">
          <span class="modal-icon"><FolderHeart size={18} aria-hidden="true" /></span>
          <h3>Franchise Collections</h3>
          <Badge variant="purple" size="xs" text={String(collections.length)} />
        </div>
        <p class="modal-sub">Inspect linked movie sagas or update TMDB collection bindings.</p>
      </div>
      <button
        type="button"
        class="close-btn"
        aria-label="Close franchise collections dialog"
        disabled={saving}
        onclick={() => {
          modalOpen = false;
          editingId = null;
        }}
      >
        <X size={18} aria-hidden="true" />
      </button>
    </div>
  {/snippet}

  <div class="modal-stack">
    {#if errorMsg}
      <div class="inline-alert" role="alert">
        <TriangleAlert size={16} aria-hidden="true" />
        <span>{errorMsg}</span>
      </div>
    {/if}

    {#if editingId !== null}
      <form class="edit-form" onsubmit={submit}>
        <label class="field-col" for="col-edit-title">
          <span class="field-caption">FRANCHISE TITLE</span>
          <input id="col-edit-title" class="cyber-input" bind:value={draftTitle} required />
        </label>

        <label class="field-col" for="col-edit-tmdb">
          <span class="field-caption">TMDB COLLECTION ID</span>
          <input
            id="col-edit-tmdb"
            class="cyber-input mono-input"
            bind:value={draftTmdbId}
            placeholder="e.g. 726871"
          />
        </label>

        <details class="advanced-ids">
          <summary>Advanced: Linked Library Movie IDs</summary>
          <label class="field-col" for="col-edit-movies">
            <span class="field-caption">COMMA-SEPARATED CATALOG MOVIE IDS</span>
            <input
              id="col-edit-movies"
              class="cyber-input mono-input"
              bind:value={draftMovieIds}
              placeholder="1, 2, 3"
            />
          </label>
        </details>

        <div class="form-actions">
          <Button variant="ghost" size="sm" onclick={cancel}>Cancel</Button>
          <Button type="submit" variant="primary" size="sm" loading={saving}
            ><Check size={16} aria-hidden="true" />
            Save Collection
          </Button>
        </div>
      </form>
    {/if}

    {#if collections.length === 0}
      <p class="empty-line">
        No movie collections linked yet. Collections populate automatically as you add or scan
        franchise movies into your library.
      </p>
    {:else}
      <ul class="list">
        {#each collections as collection (collection.id)}
          <li class="col-row">
            <div class="row-main">
              {#if collection.tmdb_id !== null && collection.tmdb_id > 0}
                <a href={resolve(`/collection/${collection.tmdb_id}`)} class="col-link">
                  {collection.title}
                </a>
              {:else}
                <strong>{collection.title}</strong>
              {/if}
              <div class="meta-row">
                {#if collection.tmdb_id !== null && collection.tmdb_id > 0}
                  <Badge variant="purple" size="xs">TMDB {collection.tmdb_id}</Badge>
                {/if}
                <span class="meta">
                  {collection.movie_ids.length}
                  {collection.movie_ids.length === 1 ? 'movie in library' : 'movies in library'}
                </span>
              </div>
            </div>
            <Button variant="ghost" size="sm" onclick={() => startEdit(collection)}
              ><Pencil size={16} aria-hidden="true" />
              Edit
            </Button>
          </li>
        {/each}
      </ul>
    {/if}
  </div>

  {#snippet footer()}
    <div class="modal-footer-actions">
      <Button
        variant="primary"
        size="sm"
        disabled={saving}
        onclick={() => {
          modalOpen = false;
          editingId = null;
        }}
      >
        Done
      </Button>
    </div>
  {/snippet}
</Modal>

<style>
  .summary-tile {
    position: relative;
    display: flex;
    flex-direction: column;
    justify-content: space-between;
    min-width: 0;
    background: var(--cui-glass);
    border: 1px solid color-mix(in srgb, var(--cui-accent) 26%, var(--cui-glass-border));
    border-radius: var(--cui-radius-md);
    box-shadow: var(--cui-shadow-glass);
    overflow: hidden;
  }

  .tile-halftone {
    position: absolute;
    inset: 0;
    background-image: radial-gradient(circle, var(--cui-accent) 1px, transparent 1px);
    background-size: 8px 8px;
    opacity: 0.04;
    pointer-events: none;
    mask-image: linear-gradient(to left, var(--cui-surface-0) 0%, transparent 68%);
    -webkit-mask-image: linear-gradient(to left, var(--cui-surface-0) 0%, transparent 68%);
  }

  .summary-tile > :not(.tile-halftone) {
    position: relative;
    z-index: var(--cui-z-base);
  }

  .tile-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--cui-space-xs);
    padding: 0.75rem 1rem;
    border-bottom: 1px solid var(--cui-glass-border);
    background: linear-gradient(
      90deg,
      color-mix(in srgb, var(--cui-accent) 14%, transparent),
      transparent 75%
    );
  }

  .tile-title-row {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    min-width: 0;
  }

  .tile-icon {
    color: var(--cui-primary);
    font-size: 1.15rem;
    flex-shrink: 0;
  }

  .tile-title-row h3 {
    margin: 0;
    font: 700 0.92rem/1.25 var(--cui-font-heading);
    color: var(--cui-text-primary);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .tile-body {
    flex: 1;
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-xs);
    padding: 0.85rem 1rem;
    min-width: 0;
  }

  .tile-desc {
    margin: 0;
    font-size: var(--cui-text-xs);
    line-height: 1.45;
    color: var(--cui-text-secondary);
  }

  .tile-desc strong {
    color: var(--cui-text-primary);
  }

  .tile-empty {
    padding: 0.65rem 0.75rem;
    border-radius: var(--cui-radius-sm);
    border: 1px dashed var(--cui-glass-border);
    background: var(--cui-surface-2);
    font-size: var(--cui-text-xs);
    color: var(--cui-text-tertiary);
  }

  .compact-list,
  .list {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .compact-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--cui-space-xs);
    padding: 0.4rem 0.6rem;
    border-radius: var(--cui-radius-control, 8px);
    background: var(--cui-surface-2);
    border: 1px solid var(--cui-glass-border);
    min-width: 0;
  }

  .row-name {
    font-size: var(--cui-text-xs);
    font-weight: 600;
    color: var(--cui-text-primary);
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .col-count {
    font-family: var(--cui-font-mono);
    font-size: 0.66rem;
    color: var(--cui-text-tertiary);
    flex-shrink: 0;
  }

  .tile-footer {
    display: flex;
    align-items: center;
    justify-content: flex-end;
    padding: 0.65rem 1rem;
    border-top: 1px solid var(--cui-glass-border);
    background: color-mix(in srgb, var(--cui-surface-1) 65%, transparent);
  }

  /* ── Modal ── */
  .modal-head-wrap {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: var(--cui-space-md);
    width: 100%;
  }

  .modal-title-line {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: var(--cui-space-xs);
  }

  .modal-icon {
    color: var(--cui-primary);
    font-size: 1.25rem;
  }

  .modal-title-line h3 {
    margin: 0;
    font-family: var(--cui-font-heading);
    font-size: var(--cui-text-lg);
    color: var(--cui-text-primary);
  }

  .modal-sub {
    margin: 4px 0 0;
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
    line-height: 1.4;
  }

  .modal-stack {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-sm);
  }

  .inline-alert {
    display: flex;
    align-items: center;
    gap: var(--cui-space-xs);
    padding: var(--cui-space-xs) var(--cui-space-sm);
    border-radius: var(--cui-radius-sm);
    background: color-mix(in srgb, var(--cui-danger) 10%, var(--cui-surface-2));
    border: 1px solid color-mix(in srgb, var(--cui-danger) 42%, transparent);
    font-size: var(--cui-text-xs);
    color: var(--cui-text-primary);
  }

  .inline-alert :global(svg) {
    color: var(--cui-danger);
  }

  .edit-form {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-sm);
    padding: var(--cui-space-md);
    border-radius: var(--cui-radius-sm);
    background: var(--cui-surface-2);
    border: 1px solid var(--cui-glass-border);
  }

  .field-col {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .field-caption {
    font-family: var(--cui-font-mono);
    font-size: 0.64rem;
    font-weight: 800;
    color: var(--cui-text-tertiary);
  }

  .cyber-input {
    min-height: 40px;
    padding: 0 0.75rem;
    border-radius: var(--cui-radius-control, 8px);
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-input-bg);
    color: var(--cui-text-primary);
    font-size: var(--cui-text-xs);
  }

  .mono-input {
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
  }

  .advanced-ids {
    border-top: 1px solid var(--cui-glass-border);
    padding-top: var(--cui-space-xs);
  }

  .advanced-ids summary {
    font-family: var(--cui-font-mono);
    font-size: 0.68rem;
    color: var(--cui-text-secondary);
    cursor: pointer;
    margin-bottom: 6px;
  }

  .form-actions,
  .modal-footer-actions {
    display: flex;
    justify-content: flex-end;
    gap: var(--cui-space-xs);
  }

  .empty-line {
    margin: 0;
    font-size: var(--cui-text-xs);
    line-height: 1.45;
    color: var(--cui-text-tertiary);
  }

  .col-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--cui-space-sm);
    padding: var(--cui-space-sm) var(--cui-space-md);
    border-radius: var(--cui-radius-sm);
    background: var(--cui-surface-2);
    border: 1px solid var(--cui-glass-border);
  }

  .row-main {
    display: flex;
    flex-direction: column;
    gap: 3px;
    min-width: 0;
  }

  .col-link {
    font-weight: 600;
    font-size: var(--cui-text-sm);
    color: var(--cui-text-primary);
    text-decoration: none;
  }

  .col-link:hover {
    color: var(--cui-primary);
    text-decoration: underline;
  }

  .meta-row {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 6px;
  }

  .meta {
    font-family: var(--cui-font-mono);
    font-size: 0.68rem;
    color: var(--cui-text-secondary);
  }
</style>
