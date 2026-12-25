<!-- Lucian UX/UI Prompt #269 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#269 -->
<script lang="ts">
  import { ConfirmDialog, type ConfirmOption } from '@media-set/core-ui';
  import type { LibraryKindDto } from '$lib/api/generated/LibraryKindDto';
  import { libraryActions } from '$lib/services/libraryCrud';

  interface Props {
    open: boolean;
    kind: LibraryKindDto;
    id: number | bigint;
    title?: string;
    onClose: () => void;
    onDeleted?: (filesRemoved: number) => void;
  }

  let { open, kind, id, title = '', onClose, onDeleted }: Props = $props();
  let busy = $state(false);
  let deleteFiles = $state(false);

  $effect(() => {
    if (open) deleteFiles = false;
  });

  const options = $derived<ConfirmOption[]>([
    {
      id: 'deleteFiles',
      label: 'Also delete its files from disk',
      description: 'Permanent deletion cannot be undone.',
      checked: false,
    },
    {
      id: 'addExclusion',
      label: 'Keep import lists from adding it back',
      description: 'Adds an exclusion entry for watchlist syncs.',
      checked: false,
    },
  ]);

  const noun = $derived(kind === 'series' ? 'series' : 'movie');

  async function handleConfirm(selected: Record<string, boolean>) {
    if (busy) return;
    busy = true;
    const result = await libraryActions.remove(
      kind,
      Number(id),
      title,
      Boolean(selected.deleteFiles),
      Boolean(selected.addExclusion),
    );
    busy = false;
    if (!result) return;
    onClose();
    onDeleted?.(result.files_removed ?? 0);
  }
</script>

<ConfirmDialog
  {open}
  {onClose}
  onConfirm={handleConfirm}
  title={`Remove ${noun} from library?`}
  description={`${title ? `"${title}" — ` : ''}Flasharr stops tracking this ${noun}: no more automatic searches or upgrades. Files on disk are kept unless you choose to delete them.`}
  tone="danger"
  confirmLabel={`Remove ${noun}`}
  cancelLabel="Cancel"
  confirmText={deleteFiles && title.trim() ? title.trim() : undefined}
  {options}
  onOptionChange={(optId, checked) => {
    if (optId === 'deleteFiles') deleteFiles = checked;
  }}
  loading={busy}
/>
