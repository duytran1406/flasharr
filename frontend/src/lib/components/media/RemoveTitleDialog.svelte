<script lang="ts">
  import { ConfirmDialog, type ConfirmOption } from '@media-set/core-ui';
  import { formatDiskSize } from '$lib/stores/arr';
  import { titleNoun, type LibraryTitleKind } from '$lib/services/libraryCrud';

  interface Props {
    open: boolean;
    kind: LibraryTitleKind;
    title: string;
    sizeOnDisk?: number | null;
    busy?: boolean;
    onCancel: () => void;
    onConfirm: (options: { deleteFiles: boolean; addExclusion: boolean }) => void;
  }

  let { open, kind, title, sizeOnDisk = null, busy = false, onCancel, onConfirm }: Props = $props();

  const noun = $derived(titleNoun(kind));
  const sizeText = $derived(
    typeof sizeOnDisk === 'number' && sizeOnDisk > 0 ? formatDiskSize(sizeOnDisk) : null,
  );
  const options = $derived<ConfirmOption[]>([
    {
      id: 'deleteFiles',
      label: 'Also delete video files from disk',
      description: sizeText
        ? `Files on disk: ${sizeText}. Deleted files cannot be recovered.`
        : 'Deleted files cannot be recovered.',
      checked: false,
    },
    {
      id: 'addExclusion',
      label: 'Keep watchlist auto-sync from adding it back',
      description: 'Adds an import-list exclusion so TMDB, Trakt or MDBList syncs skip this title.',
      checked: false,
    },
  ]);
</script>

<ConfirmDialog
  {open}
  onClose={() => !busy && onCancel()}
  onConfirm={(selected) =>
    onConfirm({
      deleteFiles: Boolean(selected.deleteFiles),
      addExclusion: Boolean(selected.addExclusion),
    })}
  title={`Remove ${noun.toLowerCase()} from library?`}
  description={`"${title}" will no longer be tracked, searched for, or upgraded.`}
  tone="danger"
  confirmLabel={`Remove ${noun}`}
  cancelLabel="Cancel"
  {options}
  loading={busy}
/>
