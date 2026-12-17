<script lang="ts">
  import { Badge, Button } from '@media-set/core-ui';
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
    <Button variant="primary" size="sm" icon="sell" onclick={startNew}>Add Tag</Button>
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
        <span>Label</span>
        <input bind:value={draftLabel} placeholder="Tag label" />
      </label>
      <div class="form-actions">
        <Button type="submit" variant="primary" size="sm" icon="check">Save</Button>
        <Button variant="ghost" size="sm" onclick={cancel}>Cancel</Button>
      </div>
    </form>
  {/if}

  <ul class="list">
    {#each tags as tag (tag.id)}
      <li>
        <Badge variant="primary" size="sm">{tag.label}</Badge>
        <div class="row-actions">
          <Button variant="ghost" size="sm" icon="edit" onclick={() => startEdit(tag)}>Edit</Button>
          <Button variant="danger" size="sm" icon="delete_outline" onclick={() => onRemove(tag.id)}>
            Remove
          </Button>
        </div>
      </li>
    {/each}
    {#if tags.length === 0}
      <li class="empty">No tags configured.</li>
    {/if}
  </ul>
</section>

<style>
  .panel {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-sm);
  }
  header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: var(--cui-space-xs);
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
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-sm);
    transition: border-color var(--cui-duration-fast) var(--cui-ease-standard);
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
    flex-wrap: wrap;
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
  .row-actions,
  .form-actions {
    display: flex;
    gap: var(--cui-space-xs);
    flex-shrink: 0;
  }
</style>
