<script lang="ts">
  import { ConfirmDialog } from '@media-set/core-ui';
  import type { LibraryKindDto } from '$lib/api/generated/LibraryKindDto';
  import { libraryActions } from '$lib/services/libraryCrud';

  interface Props {
    open: boolean;
    kind: LibraryKindDto;
    fileId: number | bigint;
    fileName?: string;
    onClose: () => void;
    onDeleted?: () => void;
  }

  let { open, kind, fileId, fileName = '', onClose, onDeleted }: Props = $props();
  let busy = $state(false);

  const displayName = $derived(fileName.split(/[/\\]/).pop() || fileName);

  async function handleConfirm() {
    if (busy) return;
    busy = true;
    const ok = await libraryActions.deleteFile(kind, Number(fileId), displayName);
    busy = false;
    if (!ok) return;
    onDeleted?.();
    onClose();
  }
</script>

<ConfirmDialog
  {open}
  {onClose}
  onConfirm={handleConfirm}
  title="Delete file from disk?"
  description={`${fileName ? `${fileName}\n\n` : ''}The file is deleted from disk and cannot be restored. The title stays in your library, so Auto-Grab can download a replacement when enabled.`}
  tone="danger"
  confirmLabel="Delete file"
  cancelLabel="Cancel"
  loading={busy}
/>
