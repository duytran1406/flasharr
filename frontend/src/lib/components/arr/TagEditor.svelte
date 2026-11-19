<script lang="ts">
  import type { TagDto } from '$lib/api/generated/TagDto';

  interface Props {
    tags: TagDto[];
    onSave: (tag: TagDto) => void;
    onRemove: (id: number) => void;
  }

  let { tags, onSave, onRemove }: Props = $props();

  let editingId = $state<number | null>(null);
  let draftLabel = $state('');

  function startNew(): void {
    editingId = 0;
    draftLabel = '';
  }

  function startEdit(tag: TagDto): void {
    editingId = tag.id;
    draftLabel = tag.label;
  }

  function cancel(): void {
    editingId = null;
    draftLabel = '';
  }

  function submit(): void {
    if (!draftLabel.trim()) return;
    onSave({ id: editingId ?? 0, label: draftLabel.trim() });
    cancel();
  }
</script>

<section class="panel">
  <header>
    <h3>Tags</h3>
    <button onclick={startNew}>Add tag</button>
  </header>

  {#if editingId !== null}
    <form class="edit-form" onsubmit={(e) => { e.preventDefault(); submit(); }}>
      <label>
        Label
        <input bind:value={draftLabel} placeholder="tag label" />
      </label>
      <div class="form-actions">
        <button type="submit">Save</button>
        <button type="button" onclick={cancel}>Cancel</button>
      </div>
    </form>
  {/if}

  <ul class="list">
    {#each tags as tag (tag.id)}
      <li>
        <span>{tag.label}</span>
        <div class="row-actions">
          <button onclick={() => startEdit(tag)}>Edit</button>
          <button class="danger" onclick={() => onRemove(tag.id)}>Remove</button>
        </div>
      </li>
    {/each}
    {#if tags.length === 0}
      <li class="empty">No tags.</li>
    {/if}
  </ul>
</section>

<style>
  .panel {
    display: flex;
    flex-direction: column;
    gap: 0.75rem;
  }
  header {
    display: flex;
    align-items: center;
    justify-content: space-between;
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
    color: var(--cui-text-primary);
  }
  li.empty {
    justify-content: center;
    color: var(--cui-text-secondary);
    font-style: italic;
  }
  .row-actions {
    display: flex;
    gap: 0.35rem;
    flex-shrink: 0;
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
  }
  button.danger {
    color: var(--cui-danger);
  }
  .form-actions {
    display: flex;
    gap: 0.5rem;
  }
</style>
