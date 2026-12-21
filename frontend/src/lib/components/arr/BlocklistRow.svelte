<script lang="ts">
  import { Film, Info, LockOpen, Tv } from 'lucide-svelte';
  /**
   * Compact Sonarr/Radarr Blocked Release Row (`BlocklistRow.svelte`).
   * Keeps table rows tight while exposing full release details & block reason in `<Modal>`.
   */
  import { Badge, Button } from '@media-set/core-ui';
  import type { BlocklistItemDto } from '$lib/api/generated/BlocklistItemDto';
  import { buildMediaMonogram, extractReleaseTraits, formatArrMediaKind } from './arrOpsHelpers';

  interface Props {
    item: BlocklistItemDto;
    checked?: boolean;
    removing?: boolean;
    disabled?: boolean;
    onToggleSelect?: () => void;
    onRemove: (id: number, library: string) => void;
    onInspect?: (item: BlocklistItemDto) => void;
  }

  let {
    item,
    checked = false,
    removing = false,
    disabled = false,
    onToggleSelect,
    onRemove,
    onInspect,
  }: Props = $props();

  const kindMeta = $derived(formatArrMediaKind(item.library));
  const monogram = $derived(buildMediaMonogram(item.title));
  const traits = $derived(extractReleaseTraits(item.title).slice(0, 3));
</script>

<tr class:row-selected={checked}>
  {#if onToggleSelect}
    <td class="col-select">
      <label class="checkbox-hit">
        <input
          type="checkbox"
          class="row-checkbox"
          {checked}
          onchange={onToggleSelect}
          aria-label={`Select ${item.title}`}
        />
      </label>
    </td>
  {/if}

  <td class="cell-title">
    <div class="media-lead">
      <div class="monogram-box" aria-hidden="true">{monogram}</div>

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
    {#if item.quality}
      <Badge variant="warning" size="xs">{item.quality}</Badge>
    {:else}
      <span class="muted-val">Any tier</span>
    {/if}
  </td>

  <td class="cell-actions">
    <div class="actions">
      {#if onInspect}
        <button
          type="button"
          class="icon-btn"
          aria-label={`Inspect ${item.title}`}
          title="Inspect block reason"
          onclick={() => onInspect(item)}
        >
          <Info size={16} aria-hidden="true" />
        </button>
      {/if}
      <Button
        variant="ghost"
        size="sm"
        loading={removing}
        disabled={removing || disabled}
        onclick={() => onRemove(item.id, item.library)}
        title="Remove from blocklist so automatic searches can consider this release again"
        ><LockOpen size={16} aria-hidden="true" />
        {removing ? 'Unblocking…' : 'Unblock'}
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

  tr:hover {
    background: var(--cui-surface-hover);
  }

  tr.row-selected {
    background: var(--cui-surface-selected);
  }

  .col-select {
    width: 3rem;
    text-align: center;
  }

  .checkbox-hit {
    display: inline-grid;
    place-items: center;
    min-width: 28px;
    min-height: 28px;
    cursor: pointer;
  }

  .row-checkbox {
    width: 24px;
    height: 24px;
    margin: 0;
    accent-color: var(--cui-primary);
    cursor: pointer;
  }

  .cell-title {
    max-width: 30rem;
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
    border: 1px solid color-mix(in srgb, var(--cui-gold) 35%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-gold) 12%, var(--cui-surface-2));
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-weight: 800;
    color: var(--cui-gold);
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
