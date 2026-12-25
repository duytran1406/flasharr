<script lang="ts">
  import { Film, Info, LockOpen, Tv } from 'lucide-svelte';
  /**
   * Compact Sonarr/Radarr Blocked Release Row (`BlocklistRow.svelte`).
   * Keeps table rows tight while exposing full release details & block reason in `<Modal>`.
   */
  import { Badge, Button, CuiTableCell, Tag, type CuiTableCellMenuItem } from '@media-set/core-ui';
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

  const menuItems = $derived.by<CuiTableCellMenuItem[]>(() => {
    const list: CuiTableCellMenuItem[] = [];
    if (onInspect) {
      list.push({
        id: 'inspect',
        label: 'Inspect block reason',
        onSelect: () => onInspect(item),
      });
    }
    list.push({
      id: 'unblock',
      label: removing ? 'Unblocking…' : 'Unblock release',
      tone: 'primary',
      disabled: removing || disabled,
      separatorBefore: list.length > 0,
      onSelect: () => onRemove(item.id, item.library),
    });
    return list;
  });
</script>

<CuiTableCell
  class={checked ? 'row-selected' : ''}
  selected={checked}
  statusColor="var(--cui-danger)"
  statusLabel="Blocked"
  leadClass="cell-title"
  menuLabel={item.title}
  {menuItems}
>
  {#snippet prefixCells()}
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
  {/snippet}

  {#snippet banner()}
    <div class="monogram-box">{monogram}</div>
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
      {#if item.quality}
        <Tag variant="format" size="xs" label={item.quality} />
      {:else}
        <span class="muted-val">Any tier</span>
      {/if}
    </td>

    <td class="cell-actions">
      <div class="actions">
        {#if onInspect}
          <button
            type="button"
            class="cui-icon-button icon-btn"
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
  {/snippet}
</CuiTableCell>
