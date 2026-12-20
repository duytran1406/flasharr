<script lang="ts">
  /**
   * Routing & Organization Tags Summary Card + Modal (`TagEditor.svelte`).
   * Displays `#tag` pills concisely on `/arr/settings` and opens full tag creation,
   * 1-click starter suggestions, renaming, and deletion inside `<Modal>`.
   */
  import { Badge, Button, Modal, Tooltip } from '@media-set/core-ui';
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

  function startRename(tag: TagDto): void {
    editingId = tag.id;
    editLabel = tag.label;
    errorMsg = '';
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
      editingId = null;
      editLabel = '';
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
  <div class="tile-halftone" aria-hidden="true"></div>

  <header class="tile-head">
    <div class="tile-title-row">
      <span class="material-icons tile-icon" aria-hidden="true">sell</span>
      <h3 id="tags-heading">Routing &amp; Organization Tags</h3>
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
          <span class="preview-tag"><b>#</b>{tag.label}</span>
        {/each}
        {#if tags.length > previewTags.length}
          <span class="more-count">+{tags.length - previewTags.length} more</span>
        {/if}
      </div>
    {/if}
  </div>

  <footer class="tile-footer">
    <Button variant="secondary" size="sm" icon="sell" onclick={() => (modalOpen = true)}>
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
          <span class="material-icons modal-icon" aria-hidden="true">sell</span>
          <h3>Routing &amp; Organization Tags</h3>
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
        <span class="material-icons" aria-hidden="true">close</span>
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
        class="cyber-input"
        type="text"
        bind:value={newLabel}
        placeholder="e.g. viet-vip, anime-4k, family"
        autocomplete="off"
      />
      <Button
        type="submit"
        variant="primary"
        size="sm"
        icon="add"
        loading={busy && editingId === null}
      >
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
        <span class="material-icons" aria-hidden="true">warning_amber</span>
        <span>{errorMsg}</span>
      </div>
    {/if}

    {#if editingId !== null}
      <form class="rename-form" onsubmit={submitRename}>
        <label class="field-col" for="arr-rename-tag-input">
          <span class="field-caption">RENAME TAG</span>
          <input id="arr-rename-tag-input" class="cyber-input" bind:value={editLabel} required />
        </label>
        <div class="rename-actions">
          <Button variant="ghost" size="sm" onclick={() => (editingId = null)}>Cancel</Button>
          <Button type="submit" variant="primary" size="sm" icon="check" loading={busy}>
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
                class="tag-icon-btn"
                aria-label={`Rename tag ${tag.label}`}
                onclick={() => startRename(tag)}
              >
                <span class="material-icons" aria-hidden="true">edit</span>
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
                <span class="material-icons" aria-hidden="true">close</span>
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
    clip: rect(0, 0, 0, 0);
    white-space: nowrap;
    border: 0;
  }

  .summary-tile {
    position: relative;
    display: flex;
    flex-direction: column;
    justify-content: space-between;
    min-width: 0;
    background: var(--cui-glass);
    border: 1px solid color-mix(in srgb, var(--cui-primary) 22%, var(--cui-glass-border));
    border-radius: var(--cui-radius-card, 12px);
    box-shadow: var(--cui-shadow-glass);
    overflow: hidden;
  }

  .tile-halftone {
    position: absolute;
    inset: 0;
    background-image: radial-gradient(circle, var(--cui-primary) 1px, transparent 1px);
    background-size: 8px 8px;
    opacity: 0.03;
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
      color-mix(in srgb, var(--cui-primary) 10%, transparent),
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

  .tile-desc code {
    font-family: var(--cui-font-mono);
    color: var(--cui-primary);
  }

  .tile-empty {
    padding: 0.65rem 0.75rem;
    border-radius: var(--cui-radius-sm);
    border: 1px dashed var(--cui-glass-border);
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
    border: 1px solid var(--cui-glass-border);
    font-family: var(--cui-font-mono);
    font-size: 0.68rem;
    color: var(--cui-text-primary);
  }

  .preview-tag b {
    color: var(--cui-primary);
    margin-inline-end: 2px;
  }

  .more-count {
    font-family: var(--cui-font-mono);
    font-size: 0.66rem;
    color: var(--cui-text-tertiary);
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

  .inline-add-form {
    display: flex;
    flex-wrap: wrap;
    gap: var(--cui-space-xs);
  }

  .cyber-input {
    flex: 1 1 10rem;
    min-width: 0;
    min-height: 40px;
    padding: 0 0.75rem;
    border-radius: var(--cui-radius-control, 8px);
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-input-bg);
    color: var(--cui-text-primary);
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
  }

  .suggestions-row {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 5px;
  }

  .suggest-caption {
    font-size: 0.7rem;
    color: var(--cui-text-tertiary);
  }

  .suggest-chip {
    padding: 3px 8px;
    border-radius: var(--cui-radius-full);
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-input-bg);
    color: var(--cui-text-secondary);
    font-family: var(--cui-font-mono);
    font-size: 0.66rem;
    cursor: pointer;
  }

  .suggest-chip:hover {
    color: var(--cui-primary);
    border-color: var(--cui-glass-border-active);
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

  .inline-alert .material-icons {
    color: var(--cui-danger);
    font-size: 1rem;
  }

  .rename-form {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-xs);
    padding: var(--cui-space-sm);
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
    border: 1px solid var(--cui-glass-border);
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
  }

  .tag-chip.editing {
    border-color: var(--cui-glass-border-active);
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

  .tag-icon-btn .material-icons {
    font-size: 0.9rem;
  }
</style>
