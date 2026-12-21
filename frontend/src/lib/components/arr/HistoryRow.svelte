<script lang="ts">
  import {
    ArrowUpFromLine,
    CircleAlert,
    CircleCheck,
    CloudDownload,
    Film,
    History,
    Info,
    RefreshCw,
    TriangleAlert,
    Tv,
  } from 'lucide-svelte';
  /**
   * Compact Sonarr/Radarr Activity History Row (`HistoryRow.svelte`).
   * Keeps table rows tight (1-line truncated destination + human event badge)
   * while exposing full release metadata & failover explanation via `<Modal>`.
   */
  import { Badge, Button } from '@media-set/core-ui';
  import type { HistoryItemDto } from '$lib/api/generated/HistoryItemDto';
  import {
    buildMediaMonogram,
    extractReleaseTraits,
    formatArrMediaKind,
    humanizeHistoryEvent,
  } from './arrOpsHelpers';

  interface Props {
    item: HistoryItemDto;
    resolving?: boolean;
    onMarkFailed: (id: number, library: string) => void;
    onInspect?: (item: HistoryItemDto) => void;
  }

  let { item, resolving = false, onMarkFailed, onInspect }: Props = $props();

  const kindMeta = $derived(formatArrMediaKind(item.library));
  const eventMeta = $derived(humanizeHistoryEvent(item.event_type, item.failed));
  const isFailed = $derived(eventMeta.bucket === 'failed');
  const monogram = $derived(buildMediaMonogram(item.title));
  const traits = $derived(extractReleaseTraits(item.title).slice(0, 3));
  const eventIcons: Record<string, typeof History> = {
    error_outline: CircleAlert,
    upgrade: ArrowUpFromLine,
    check_circle: CircleCheck,
    cloud_download: CloudDownload,
  };
  const EventIcon = $derived(eventIcons[eventMeta.icon] ?? History);
</script>

<tr class:row-failed={isFailed}>
  <td class="cell-title">
    <div class="media-lead">
      <div
        class="monogram-box"
        class:is-movie={kindMeta.kind === 'movie'}
        class:is-failed={isFailed}
        aria-hidden="true"
      >
        {monogram}
      </div>

      <div class="title-stack">
        <span class="release-title" title={item.title}>{item.title}</span>
        {#if traits.length > 0}
          <div class="meta-line">
            {#each traits as trait (trait)}
              <span class="trait-chip">{trait}</span>
            {/each}
          </div>
        {/if}
      </div>
    </div>
  </td>

  <td>
    <Badge variant={kindMeta.badgeVariant} size="xs">
      <span class="badge-icon"
        >{#if kindMeta.icon === 'movie'}<Film size={16} aria-hidden="true" />{:else}<Tv
            size={16}
            aria-hidden="true"
          />{/if}</span
      >
      <span>{kindMeta.label}</span>
    </Badge>
  </td>

  <td>
    <Badge variant={eventMeta.variant} size="xs" title={eventMeta.explanation}>
      <span class="badge-icon"><EventIcon size={16} aria-hidden="true" /></span>
      <span>{eventMeta.label}</span>
    </Badge>
  </td>

  <td>
    {#if item.quality}
      <Badge variant="quality" size="xs">{item.quality}</Badge>
    {:else}
      <span class="muted-val">Auto</span>
    {/if}
  </td>

  <td class="cell-source" title={item.downloaded ?? ''}>
    {#if item.downloaded}
      <span class="source-mono">{item.downloaded}</span>
    {:else}
      <span class="muted-val">Managed</span>
    {/if}
  </td>

  <td class="cell-actions">
    <div class="actions">
      {#if onInspect}
        <button
          type="button"
          class="icon-btn"
          aria-label={`Inspect ${item.title}`}
          title="Inspect history event details"
          onclick={() => onInspect(item)}
        >
          <Info size={16} aria-hidden="true" />
        </button>
      {/if}
      <Button
        variant={isFailed ? 'primary' : 'ghost'}
        size="sm"
        loading={resolving}
        onclick={() => onMarkFailed(item.id, item.library)}
        title="Blocklists this release and triggers an automated search for another copy"
      >
        {#if isFailed}<RefreshCw size={16} aria-hidden="true" />{:else}<TriangleAlert
            size={16}
            aria-hidden="true"
          />{/if}
        {resolving ? 'Blocking…' : 'Block & Search'}
      </Button>
    </div>
  </td>
</tr>

<style>
  td {
    padding: 0.55rem var(--cui-space-md);
    text-align: left;
    border-bottom: 1px solid var(--cui-glass-border);
    vertical-align: middle;
  }

  tr {
    transition: background var(--cui-duration-fast) var(--cui-ease-standard);
  }

  tr.row-failed {
    background: color-mix(in srgb, var(--cui-danger) 6%, transparent);
  }

  tr:hover {
    background: var(--cui-surface-hover);
  }

  tr.row-failed:hover {
    background: color-mix(in srgb, var(--cui-danger) 11%, transparent);
  }

  .cell-title {
    max-width: 24rem;
  }

  .media-lead {
    display: flex;
    align-items: center;
    gap: var(--cui-space-xs);
    min-width: 0;
  }

  .monogram-box {
    width: 32px;
    height: 32px;
    flex-shrink: 0;
    display: grid;
    place-items: center;
    border-radius: var(--cui-radius-sm);
    border: 1px solid var(--cui-glass-border);
    background: color-mix(in srgb, var(--cui-primary) 12%, var(--cui-surface-2));
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-weight: 800;
    color: var(--cui-primary);
  }

  .monogram-box.is-movie {
    background: color-mix(in srgb, var(--cui-secondary) 12%, var(--cui-surface-2));
    color: var(--cui-secondary);
  }

  .monogram-box.is-failed {
    background: color-mix(in srgb, var(--cui-danger) 15%, var(--cui-surface-2));
    border-color: color-mix(in srgb, var(--cui-danger) 40%, var(--cui-glass-border));
    color: var(--cui-danger);
  }

  .title-stack {
    display: flex;
    flex-direction: column;
    gap: 3px;
    min-width: 0;
  }

  .release-title {
    font-weight: 600;
    color: var(--cui-text-primary);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .meta-line {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 4px;
  }

  .trait-chip {
    padding: 1px 5px;
    border-radius: var(--cui-radius-sm);
    background: var(--cui-input-bg-heavy);
    border: 1px solid var(--cui-glass-border);
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
  }

  .badge-icon {
    display: inline-flex;
    font-size: 0.85rem;
    margin-inline-end: 3px;
  }

  .cell-source {
    max-width: 14rem;
  }

  .source-mono {
    display: block;
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .muted-val {
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    color: var(--cui-text-tertiary);
  }

  .cell-actions {
    text-align: end;
    white-space: nowrap;
  }

  .actions {
    display: inline-flex;
    align-items: center;
    justify-content: flex-end;
    gap: 6px;
  }

  .icon-btn {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 32px;
    height: 32px;
    flex-shrink: 0;
    padding: 0;
    border-radius: var(--cui-radius-sm);
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-input-bg);
    color: var(--cui-text-secondary);
    cursor: pointer;
  }

  .icon-btn:hover {
    color: var(--cui-primary);
    border-color: var(--cui-glass-border-active);
  }

  @media (pointer: coarse) {
    .icon-btn {
      min-width: var(--cui-touch-min);
      min-height: var(--cui-touch-min);
    }
  }
</style>
