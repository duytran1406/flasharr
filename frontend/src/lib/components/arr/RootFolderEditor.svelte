<script lang="ts">
  import { Button } from '@media-set/core-ui';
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
    if (bytes === null || bytes === undefined) return '-';
    if (bytes === 0) return '0 B';
    const k = 1024;
    const units = ['B', 'KiB', 'MiB', 'GiB', 'TiB'];
    const i = Math.min(units.length - 1, Math.floor(Math.log(bytes) / Math.log(k)));
    return `${(bytes / Math.pow(k, i)).toFixed(1)} ${units[i]}`;
  }
</script>

<section class="panel">
  <header>
    <h3>Root Folders</h3>
  </header>

  <form
    class="add-form"
    onsubmit={(e) => {
      e.preventDefault();
      submit();
    }}
  >
    <input bind:value={draftPath} placeholder="/path/to/media" aria-label="New root folder path" />
    <Button type="submit" variant="primary" size="sm" icon="create_new_folder">Add</Button>
  </form>

  <ul class="list">
    {#each folders as folder (folder.id)}
      <li>
        <div class="row-main">
          <strong class="folder-path">{folder.path}</strong>
          <span class="meta">Free: {fmt(folder.free_space)}</span>
        </div>
        <Button
          variant="danger"
          size="sm"
          icon="delete_outline"
          onclick={() => onRemove(folder.id)}
        >
          Remove
        </Button>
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
    gap: var(--cui-space-sm);
  }
  h3 {
    margin: 0;
    font-family: var(--cui-font-heading);
    font-size: var(--cui-text-base);
    color: var(--cui-text-primary);
  }
  .add-form {
    display: flex;
    flex-wrap: wrap;
    gap: var(--cui-space-xs);
  }
  .add-form input {
    flex: 1 1 14rem;
    min-width: 0;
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
  .add-form input:focus {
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
  .row-main {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-xxs);
    min-width: 0;
  }
  .folder-path {
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-sm);
    word-break: break-all;
  }
  .meta {
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    color: var(--cui-text-secondary);
    font-size: var(--cui-text-xs);
  }
</style>
