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
  import { Badge, Button, CuiTableCell, Tag, type CuiTableCellMenuItem } from '@media-set/core-ui';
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

  const statusColor = $derived.by(() => {
    if (isFailed) return 'var(--cui-danger)';
    if (eventMeta.bucket === 'imported') return 'var(--cui-success)';
    if (eventMeta.bucket === 'upgraded') return 'var(--cui-accent)';
    return 'var(--cui-primary)';
  });

  const menuItems = $derived.by<CuiTableCellMenuItem[]>(() => {
    const list: CuiTableCellMenuItem[] = [];
    if (onInspect) {
      list.push({
        id: 'inspect',
        label: 'Inspect event',
        onSelect: () => onInspect(item),
      });
    }
    list.push({
      id: 'block',
      label: resolving ? 'Blocking…' : 'Block & Search',
      tone: 'danger',
      disabled: resolving,
      separatorBefore: list.length > 0,
      onSelect: () => onMarkFailed(item.id, item.library),
    });
    return list;
  });
</script>

<CuiTableCell
  class={isFailed ? 'row-failed' : ''}
  error={isFailed}
  {statusColor}
  statusLabel={eventMeta.label}
  leadClass="cell-title"
  menuLabel={item.title}
  {menuItems}
>
  {#snippet banner()}
    <div class="monogram-box" class:is-movie={kindMeta.kind === 'movie'} class:is-failed={isFailed}>
      {monogram}
    </div>
  {/snippet}

  {#snippet lead()}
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
  {/snippet}

  {#snippet cells()}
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
        <Tag variant="format" size="xs" label={item.quality} />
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
            class="cui-icon-button icon-btn"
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
  {/snippet}
</CuiTableCell>
