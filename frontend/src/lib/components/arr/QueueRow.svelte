<script lang="ts">
  import { ProgressBar } from '@media-set/core-ui';
  import { Film, Info, Tv, X, Zap } from 'lucide-svelte';
  /**
   * Compact Sonarr/Radarr Activity Queue Row (`QueueRow.svelte`).
   * Keeps table rows tight and scannable while routing verbose stage notes and
   * removal confirmation through `@media-set/core-ui` `<Modal>` dialogs.
   */
  import { Badge, Button, CuiTableCell, type CuiTableCellMenuItem } from '@media-set/core-ui';
  import type { QueueItemDto } from '$lib/api/generated/QueueItemDto';
  import {
    buildMediaMonogram,
    extractReleaseTraits,
    formatArrMediaKind,
    formatQueueBytes,
    formatQueueEta,
    humanizeQueueStage,
  } from './arrOpsHelpers';

  interface Props {
    item: QueueItemDto;
    onRemove: (id: number, library: string) => void;
    onGrab: (id: number, library: string) => void;
    onInspect?: (item: QueueItemDto) => void;
    onRequestRemove?: (item: QueueItemDto) => void;
  }

  let { item, onRemove, onGrab, onInspect, onRequestRemove }: Props = $props();

  const clampedPct = $derived(
    Number.isFinite(item.progress) ? Math.max(0, Math.min(100, item.progress)) : 0,
  );
  const kindMeta = $derived(formatArrMediaKind(item.library));
  const stage = $derived(humanizeQueueStage(item.status, clampedPct));
  const monogram = $derived(buildMediaMonogram(item.title));
  const traits = $derived(extractReleaseTraits(item.title).slice(0, 3));
  const isDeterminate = $derived(clampedPct > 0 || stage.isTerminal);
  const etaLabel = $derived(formatQueueEta(item.eta, item.status));
  const remainingLabel = $derived(
    item.size_left <= 0 ? 'Complete' : `${formatQueueBytes(item.size_left)} left`,
  );

  const statusColor = $derived.by(() => {
    if (stage.isHeld) return 'var(--cui-warning)';
    if (stage.isDone) return 'var(--cui-success)';
    if (stage.isTerminal) return 'var(--cui-danger)';
    return 'var(--cui-primary)';
  });

  const menuItems = $derived.by<CuiTableCellMenuItem[]>(() => {
    const list: CuiTableCellMenuItem[] = [];
    if (stage.isHeld) {
      list.push({
        id: 'grab',
        label: 'Grab Now',
        tone: 'primary',
        onSelect: () => onGrab(item.id, item.library),
      });
    }
    if (onInspect) {
      list.push({
        id: 'inspect',
        label: 'Inspect transfer',
        onSelect: () => onInspect(item),
      });
    }
    list.push({
      id: 'remove',
      label: 'Remove from queue',
      tone: 'danger',
      separatorBefore: list.length > 0,
      onSelect: () => {
        if (onRequestRemove) onRequestRemove(item);
        else onRemove(item.id, item.library);
      },
    });
    return list;
  });
</script>

<CuiTableCell
  {statusColor}
  statusLabel={stage.label}
  leadClass="cell-title"
  menuLabel={item.title}
  {menuItems}
>
  {#snippet banner()}
    <div class="monogram-box" class:is-movie={kindMeta.kind === 'movie'}>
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
      <Badge variant={stage.variant} size="xs" title={stage.detail} noDot={false}>
        <span>{stage.label}</span>
      </Badge>
    </td>

    <td class="cell-progress">
      <div class="progress-wrap">
        <ProgressBar
          label={`${item.title} progress`}
          progress={clampedPct}
          determinate={isDeterminate}
          done={stage.isDone}
        />
        <span class="pct">
          {isDeterminate
            ? `${clampedPct.toFixed(clampedPct > 0 && clampedPct < 100 ? 1 : 0)}%`
            : 'QUEUED'}
        </span>
      </div>
    </td>

    <td class="cell-mono">
      {#if item.size > 0}
        <span class="size-total">{formatQueueBytes(item.size)}</span>
        <span class="size-sub" class:is-done={item.size_left <= 0}>{remainingLabel}</span>
      {:else}
        <span class="muted-val">Pending</span>
      {/if}
    </td>

    <td class="cell-mono">
      <span class="eta" class:is-hold={stage.isHeld}>{etaLabel}</span>
    </td>

    <td class="cell-actions">
      <div class="actions">
        {#if stage.isHeld}
          <Button
            variant="primary"
            size="sm"
            onclick={() => onGrab(item.id, item.library)}
            title="Bypass delay hold and start downloading immediately"
            ><Zap size={16} aria-hidden="true" />
            Grab Now
          </Button>
        {/if}
        {#if onInspect}
          <button
            type="button"
            class="cui-icon-button icon-btn"
            aria-label={`Inspect ${item.title}`}
            title="Inspect transfer details"
            onclick={() => onInspect(item)}
          >
            <Info size={16} aria-hidden="true" />
          </button>
        {/if}
        <button
          type="button"
          class="cui-icon-button icon-btn danger"
          aria-label={`Remove ${item.title} from queue`}
          title="Remove from queue"
          onclick={() => {
            if (onRequestRemove) onRequestRemove(item);
            else onRemove(item.id, item.library);
          }}
        >
          <X size={18} aria-hidden="true" />
        </button>
      </div>
    </td>
  {/snippet}
</CuiTableCell>

<style>
  .cell-progress {
    white-space: nowrap;
  }

  .progress-wrap {
    display: inline-grid;
    grid-template-columns: 6rem auto;
    align-items: center;
    gap: var(--cui-space-xs);
  }
</style>
