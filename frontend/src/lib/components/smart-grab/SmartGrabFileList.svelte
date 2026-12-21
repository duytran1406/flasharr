<script lang="ts">
  import { Badge } from '@media-set/core-ui';
  import SourceSummary from '../smart-search/SourceSummary.svelte';
  import { formatResultSize } from '../smart-search/resultUtils';
  import type { SmartGrabFile } from './smartGrabUtils';

  interface Props {
    files: SmartGrabFile[];
  }

  let { files }: Props = $props();

  const fileLabel = (entry: SmartGrabFile) =>
    entry.file.packageSelection
      ? `Season ${entry.seasonNum} · Episode ${entry.epNum} · ${entry.file.file_idx == null ? 'included in release' : `package file #${entry.file.file_idx}`}`
      : entry.file.name;
</script>

<div class="files-list" role="list">
  {#each files as entry, idx (`${entry.seasonNum}:${entry.epNum}:${idx}`)}
    <div class="file-item" role="listitem">
      <Badge
        text={`E${entry.epNum}`}
        variant={entry.isFallback ? 'warning' : 'primary'}
        size="xs"
      />
      <div class="file-main">
        <div class="file-name" title={fileLabel(entry)}>{fileLabel(entry)}</div>
        <SourceSummary file={entry.file} kind="episode" compact />
      </div>
      <span class="file-size"
        >{entry.file.packageSelection && !entry.file.size
          ? 'Package item'
          : formatResultSize(entry.file.size ?? 0)}</span
      >
    </div>
  {/each}
</div>

<style>
  .files-list {
    margin-top: 12px;
    padding: 12px;
    background: var(--cui-input-bg);
    border-radius: var(--cui-radius-md);
    border: 1px solid var(--cui-glass-border);
    max-height: 300px;
    overflow-y: auto;
  }

  .file-item {
    display: flex;
    align-items: flex-start;
    gap: 10px;
    padding: 8px 0;
    border-bottom: 1px solid var(--cui-glass-border);
  }

  .file-item:last-child {
    border-bottom: none;
  }

  .file-main {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 0.35rem;
  }

  .file-name {
    font-size: 12px;
    color: var(--cui-text-primary);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .file-size {
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    font-size: 11px;
    color: var(--cui-text-tertiary);
    flex-shrink: 0;
  }

  @media (max-width: 768px) {
    .file-item {
      flex-wrap: wrap;
      gap: 0.5rem;
      padding: 0.5rem;
    }
    .file-main {
      flex-basis: 100%;
      order: 2;
    }
    .file-name {
      font-size: 0.65rem;
    }
  }
</style>
