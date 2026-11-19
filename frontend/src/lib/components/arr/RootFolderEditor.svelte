<script lang="ts">
  import type { RootFolderDto } from '$lib/api/generated/RootFolderDto';

  interface Props {
    folders: RootFolderDto[];
    onAdd: (path: string) => void;
    onRemove: (id: number) => void;
  }

  let { folders, onAdd, onRemove }: Props = $props();

  let draftPath = $state('');

  function submit(): void {
    const path = draftPath.trim();
    if (!path) return;
    onAdd(path);
    draftPath = '';
  }

  function fmt(bytes: number | null): string {
    if (bytes === null || bytes === undefined) return '—';
    if (bytes === 0) return '0 B';
    const k = 1024;
    const units = ['B', 'KB', 'MB', 'GB', 'TB'];
    const i = Math.floor(Math.log(bytes) / Math.log(k));
    return `${(bytes / Math.pow(k, i)).toFixed(1)} ${units[i]}`;
  }
</script>

<section class="panel">
  <header>
    <h3>Root Folders</h3>
  </header>

  <form class="add-form" onsubmit={(e) => { e.preventDefault(); submit(); }}>
    <input bind:value={draftPath} placeholder="/path/to/media" />
    <button type="submit">Add</button>
  </form>

  <ul class="list">
    {#each folders as folder (folder.id)}
      <li>
        <div class="row-main">
          <strong>{folder.path}</strong>
          <span class="meta">Free: {fmt(folder.free_space)}</span>
        </div>
        <button class="danger" onclick={() => onRemove(folder.id)}>Remove</button>
      </li>
    {/each}
    {#if folders.length === 0}
      <li class="empty">No root folders configured.</li>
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
  .add-form {
    display: flex;
    gap: 0.5rem;
  }
  .add-form input {
    flex: 1;
    min-height: var(--cui-touch-min);
    border: 1px solid var(--cui-input-border);
    border-radius: var(--cui-radius-sm);
    background: var(--cui-input-bg);
    color: var(--cui-text-primary);
    padding: 0.55rem 0.75rem;
    font: inherit;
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
  button.danger {
    color: var(--cui-danger);
  }
</style>
