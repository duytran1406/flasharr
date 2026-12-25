<script lang="ts">
  import { Badge } from '@media-set/core-ui';
  import SmartGrabSourceSummary from './SmartGrabSourceSummary.svelte';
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
        <SmartGrabSourceSummary file={entry.file} kind="episode" compact />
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
    border-top: 1px solid var(--cui-line, var(--cui-glass-border));
    max-height: 300px;
    overflow-y: auto;
    scrollbar-gutter: stable;
    overscroll-behavior: contain;
  }
  .file-item {
    display: flex;
    align-items: flex-start;
    gap: var(--cui-space-xs);
    padding: var(--cui-space-xs);
    border-bottom: 1px solid var(--cui-line, var(--cui-glass-border));
    transition: background-color var(--cui-duration-fast) var(--cui-ease-out);
  }
  @media (hover: hover) {
    .file-item:hover {
      background: var(--cui-surface-hover);
    }
  }
  .file-item:last-child {
    border-bottom: none;
  }
  .file-main {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-xxs);
  }
  .file-name {
    font-size: var(--cui-text-xs);
    color: var(--cui-text-primary);
    overflow-wrap: anywhere;
  }
  .file-size {
    font: 500 var(--cui-text-xs) var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    color: var(--cui-text-secondary);
    min-width: 5.5rem;
    text-align: end;
    flex-shrink: 0;
  }
  @media (max-width: 768px) {
    .file-item {
      flex-wrap: wrap;
    }
    .file-main {
      flex-basis: 100%;
      order: 2;
    }
    .file-size {
      min-width: 0;
      margin-inline-start: auto;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .file-item {
      transition: none;
    }
  }
</style>
