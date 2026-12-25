<script lang="ts">
  import { tick } from 'svelte';
  import { Check, Pencil, Plus, Tag, TriangleAlert, X } from 'lucide-svelte';
  /**
   * Routing & Organization Tags Summary Card + Modal (`TagEditor.svelte`).
   * Displays `#tag` pills concisely on `/arr/settings` and opens full tag creation,
   * 1-click starter suggestions, renaming, and deletion inside `<Modal>`.
   */
  import { Badge, Button, Modal, Tag as CuiTag, Tooltip } from '@media-set/core-ui';
  import type { TagDto } from '$lib/api/generated/TagDto';

  interface Props {
    tags: TagDto[];
    onSave: (tag: TagDto) => Promise<void> | void;
    onRemove: (id: number) => Promise<void> | void;
  }

  let { tags, onSave, onRemove }: Props = $props();

  const SUGGESTED_TAGS = ['viet-vip', 'anime-4k', 'family', 'dolby-theater'] as const;

  let modalOpen = $state(false);
  let newLabel = $state('');
  let editingId = $state<number | null>(null);
  let editLabel = $state('');
  let renameInput = $state<HTMLInputElement>();
  let busy = $state(false);
  let errorMsg = $state('');

  const availableSuggestions = $derived(
    SUGGESTED_TAGS.filter((s) => !tags.some((t) => t.label.toLowerCase() === s)),
  );
  const previewTags = $derived(tags.slice(0, 6));

  async function addLabel(raw: string): Promise<void> {
    const clean = raw.trim().replace(/^#+/, '');
    if (!clean) {
      errorMsg = 'Enter a tag label such as viet-vip or anime-4k.';
      return;
    }
    errorMsg = '';
    busy = true;
    try {
      await onSave({ id: 0, label: clean });
      newLabel = '';
    } catch (err) {
      errorMsg = err instanceof Error ? err.message : 'Could not create tag.';
    } finally {
      busy = false;
    }
  }

  async function startRename(tag: TagDto): Promise<void> {
    editingId = tag.id;
    editLabel = tag.label;
    errorMsg = '';
    await tick();
    renameInput?.focus();
    renameInput?.select();
  }

  async function finishRename(): Promise<void> {
    const id = editingId;
    editingId = null;
    editLabel = '';
    errorMsg = '';
    await tick();
    document.getElementById(`arr-rename-tag-${id}`)?.focus();
  }

  async function submitRename(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    if (editingId === null) return;
    const clean = editLabel.trim().replace(/^#+/, '');
    if (!clean) {
      errorMsg = 'Tag label must not be empty.';
      return;
    }
    errorMsg = '';
    busy = true;
    try {
      await onSave({ id: editingId, label: clean });
      void finishRename();
    } catch (err) {
      errorMsg = err instanceof Error ? err.message : 'Could not rename tag.';
    } finally {
      busy = false;
    }
  }

  async function handleRemove(id: number): Promise<void> {
    errorMsg = '';
    busy = true;
    try {
      await onRemove(id);
      if (editingId === id) editingId = null;
    } catch (err) {
      errorMsg = err instanceof Error ? err.message : 'Could not remove tag.';
    } finally {
      busy = false;
    }
  }
</script>

<article class="summary-tile" aria-labelledby="tags-heading">
  <header class="tile-head">
    <div class="tile-title-row">
      <span class="tile-icon"><Tag size={18} aria-hidden="true" /></span>
      <h3 id="tags-heading">Routing &amp; organization tags</h3>
    </div>
    <Badge variant="default" size="xs" text={`${tags.length} TAGS`} />
  </header>

  <div class="tile-body">
    <p class="tile-desc">
      Shared labels for Movies, TV Series, and synced Watchlists (<code>#outside-list</code> auto-applied).
    </p>

    {#if tags.length === 0}
      <div class="tile-empty">
        <span>No custom tags created yet.</span>
      </div>
    {:else}
      <div class="tag-pills-preview">
        {#each previewTags as tag (tag.id)}
          <CuiTag variant="user" size="xs" label={tag.label} />
        {/each}
        {#if tags.length > previewTags.length}
          <span class="more-count">+{tags.length - previewTags.length} more</span>
        {/if}
      </div>
    {/if}
  </div>

  <footer class="tile-footer">
    <Button variant="secondary" size="sm" onclick={() => (modalOpen = true)}
      ><Tag size={16} aria-hidden="true" />
      {tags.length > 0 ? 'Manage Tags' : 'Add Tags'}
    </Button>
  </footer>
</article>

<Modal
  open={modalOpen}
  onClose={() => {
    if (!busy) modalOpen = false;
  }}
  maxWidth="540px"
  accent="var(--cui-primary)"
  ariaLabel="Manage Routing & Organization Tags"
>
  {#snippet header()}
    <div class="modal-head-wrap">
      <div>
        <div class="modal-title-line">
          <span class="modal-icon"><Tag size={18} aria-hidden="true" /></span>
          <h3>Routing &amp; organization tags</h3>
          <Badge variant="default" size="xs" text={String(tags.length)} />
        </div>
        <p class="modal-sub">
          Attach shared labels to filter libraries and pair titles with routing rules.
        </p>
      </div>
      <button
        type="button"
        class="close-btn"
        aria-label="Close tags dialog"
        disabled={busy}
        onclick={() => (modalOpen = false)}
      >
        <X size={18} aria-hidden="true" />
      </button>
    </div>
  {/snippet}

  <div class="modal-stack">
    <form
      class="inline-add-form"
      onsubmit={(e) => {
        e.preventDefault();
        void addLabel(newLabel);
      }}
    >
      <label class="sr-only" for="arr-new-tag-input">New tag label</label>
      <input
        id="arr-new-tag-input"
        class="cui-field cyber-input"
        type="text"
        bind:value={newLabel}
        placeholder="e.g. viet-vip, anime-4k, family"
        autocomplete="off"
      />
      <Button type="submit" variant="primary" size="sm" loading={busy && editingId === null}
        ><Plus size={16} aria-hidden="true" />
        Add Tag
      </Button>
    </form>

    {#if availableSuggestions.length > 0}
      <div class="suggestions-row">
        <span class="suggest-caption">Quick add:</span>
        {#each availableSuggestions as suggestion (suggestion)}
          <button
            type="button"
            class="suggest-chip"
            disabled={busy}
            onclick={() => void addLabel(suggestion)}
          >
            +{suggestion}
          </button>
        {/each}
      </div>
    {/if}

    {#if errorMsg}
      <div class="inline-alert" role="alert">
        <TriangleAlert size={16} aria-hidden="true" />
        <span>{errorMsg}</span>
      </div>
    {/if}

    {#if editingId !== null}
      <form class="rename-form" onsubmit={submitRename}>
        <label class="field-col" for="arr-rename-tag-input">
          <span class="field-caption">Rename tag</span>
          <input
            id="arr-rename-tag-input"
            bind:this={renameInput}
            class="cui-field cyber-input"
            bind:value={editLabel}
            required
          />
        </label>
        <div class="rename-actions">
          <Button variant="ghost" size="sm" disabled={busy} onclick={finishRename}>Cancel</Button>
          <Button type="submit" variant="primary" size="sm" loading={busy}
            ><Check size={16} aria-hidden="true" />
            Save Name
          </Button>
        </div>
      </form>
    {/if}

    {#if tags.length === 0}
      <p class="empty-line">No custom tags created yet.</p>
    {:else}
      <ul class="tag-matrix" aria-label="Configured tags">
        {#each tags as tag (tag.id)}
          <li class="tag-chip" class:editing={editingId === tag.id}>
            <span class="tag-hash">#</span>
            <span class="tag-name">{tag.label}</span>
            <Tooltip text={`Rename ${tag.label}`}>
              <button
                type="button"
                id="arr-rename-tag-{tag.id}"
                disabled={busy}
                class="tag-icon-btn"
                aria-label={`Rename tag ${tag.label}`}
                onclick={() => startRename(tag)}
              >
                <Pencil size={16} aria-hidden="true" />
              </button>
            </Tooltip>
            <Tooltip text={`Remove ${tag.label}`}>
              <button
                type="button"
                class="tag-icon-btn danger"
                aria-label={`Remove tag ${tag.label}`}
                disabled={busy}
                onclick={() => void handleRemove(tag.id)}
              >
                <X size={18} aria-hidden="true" />
              </button>
            </Tooltip>
          </li>
        {/each}
      </ul>
    {/if}
  </div>

  {#snippet footer()}
    <div class="modal-footer-actions">
      <Button variant="primary" size="sm" disabled={busy} onclick={() => (modalOpen = false)}>
        Done
      </Button>
    </div>
  {/snippet}
</Modal>

<style>
  .sr-only {
    position: absolute;
    width: 1px;
    height: 1px;
    padding: 0;
    margin: -1px;
    overflow: hidden;
    clip-path: inset(50%);
    white-space: nowrap;
    border: 0;
  }

  .summary-tile {
    position: relative;
    display: flex;
    flex-direction: column;
    justify-content: space-between;
    min-width: 0;
    background: var(--cui-surface-1);
    border: 1px solid color-mix(in srgb, var(--cui-primary) 22%, var(--cui-line));
    border-radius: var(--cui-radius-md);
    overflow: hidden;
  }

  .tile-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--cui-space-xs);
    padding: 0.75rem 1rem;
    border-bottom: 1px solid var(--cui-line);
    background: var(--cui-surface-1);
  }

  .tile-title-row {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    min-width: 0;
  }

  .tile-icon {
    color: var(--cui-primary);
    font-size: var(--cui-text-lg);
    flex-shrink: 0;
  }

  .tile-title-row h3 {
    margin: 0;
    font: 700 var(--cui-text-sm)/1.25 var(--cui-font-heading);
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

  .tile-desc code {
    font-family: var(--cui-font-mono);
    color: var(--cui-primary);
  }

  .tile-empty {
    padding: 0.65rem 0.75rem;
    border-radius: var(--cui-radius-sm);
    border: 1px dashed var(--cui-line);
    background: var(--cui-surface-2);
    font-size: var(--cui-text-xs);
    color: var(--cui-text-tertiary);
  }

  .tag-pills-preview {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
  }

  .preview-tag {
    padding: 3px 8px;
    border-radius: var(--cui-radius-full);
    background: var(--cui-surface-2);
    border: 1px solid var(--cui-line);
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    color: var(--cui-text-primary);
  }

  .preview-tag b {
    color: var(--cui-primary);
    margin-inline-end: 2px;
  }

  .more-count {
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    color: var(--cui-text-tertiary);
  }

  .tile-footer {
    display: flex;
    align-items: center;
    justify-content: flex-end;
    padding: 0.65rem 1rem;
    border-top: 1px solid var(--cui-line);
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
    font-size: var(--cui-text-xl);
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

  .inline-add-form {
    display: flex;
    flex-wrap: wrap;
    gap: var(--cui-space-xs);
  }

  .cyber-input {
    flex: 1 1 10rem;
    min-width: 0;
    font-family: var(--cui-font-mono);
  }

  .suggestions-row {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 5px;
  }

  .suggest-caption {
    font-size: var(--cui-text-xs);
    color: var(--cui-text-tertiary);
  }

  .suggest-chip {
    padding: 3px 8px;
    border-radius: var(--cui-radius-full);
    border: 1px solid var(--cui-line);
    background: var(--cui-input-bg);
    color: var(--cui-text-secondary);
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    cursor: pointer;
  }

  .suggest-chip:hover {
    color: var(--cui-primary);
    border-color: var(--cui-input-focus);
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

  .rename-form {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-xs);
    padding: var(--cui-space-sm);
    border-radius: var(--cui-radius-sm);
    background: var(--cui-surface-2);
    border: 1px solid var(--cui-line);
  }

  .field-col {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .field-caption {
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-weight: 800;
    color: var(--cui-text-tertiary);
  }

  .rename-actions,
  .modal-footer-actions {
    display: flex;
    justify-content: flex-end;
    gap: var(--cui-space-xs);
  }

  .empty-line {
    margin: 0;
    font-size: var(--cui-text-xs);
    color: var(--cui-text-tertiary);
  }

  .tag-matrix {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }

  .tag-chip {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    padding: 4px 8px;
    border-radius: var(--cui-radius-full);
    background: var(--cui-surface-2);
    border: 1px solid var(--cui-line);
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
  }

  .tag-chip.editing {
    border-color: var(--cui-input-focus);
  }

  .tag-hash {
    color: var(--cui-primary);
    font-weight: 800;
  }

  .tag-name {
    color: var(--cui-text-primary);
    font-weight: 600;
  }

  .tag-icon-btn {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 24px;
    height: 24px;
    padding: 0;
    border: none;
    border-radius: var(--cui-radius-full);
    background: transparent;
    color: var(--cui-text-tertiary);
    cursor: pointer;
  }

  .tag-icon-btn:hover {
    color: var(--cui-primary);
    background: var(--cui-surface-hover);
  }

  .tag-icon-btn.danger:hover {
    color: var(--cui-danger);
  }
</style>
