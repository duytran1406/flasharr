<script lang="ts">
  import { ConfirmDialog } from '@media-set/core-ui';

  interface Props {
    open: boolean;
    label: string;
    path?: string | null;
    busy?: boolean;
    monitored?: boolean;
    onCancel: () => void;
    onConfirm: () => void;
  }

  let {
    open,
    label,
    path = null,
    busy = false,
    monitored = true,
    onCancel,
    onConfirm,
  }: Props = $props();
</script>

<ConfirmDialog
  {open}
  onClose={() => !busy && onCancel()}
  onConfirm={() => onConfirm()}
  title="Delete file from disk?"
  description={`Deleting the video file for "${label}" is permanent and cannot be undone.${path ? ` (${path})` : ''} ${monitored ? 'This title is monitored. Flasharr may replace this file if Auto-Grab is enabled.' : 'This title is unmonitored. You can search manually for a replacement.'}`}
  tone="danger"
  confirmLabel="Delete File"
  cancelLabel="Keep File"
  loading={busy}
/>
