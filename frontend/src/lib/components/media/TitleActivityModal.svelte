<script lang="ts">
  import { X } from 'lucide-svelte';
  import { resolve } from '$app/paths';
  import { Button, Modal } from '@media-set/core-ui';
  import TitleActivityPanel from './TitleActivityPanel.svelte';
  import type { LibraryTitleController } from './libraryTitleController.svelte';

  interface Props {
    open: boolean;
    controller: LibraryTitleController;
    title: string;
    onClose: () => void;
    onChanged?: () => void;
  }

  let { open, controller, title, onClose, onChanged }: Props = $props();
</script>

<Modal {open} {onClose} maxWidth="860px" ariaLabel={`Activity, history and blocklist for ${title}`}>
  {#snippet header()}
    <div>
      <h2 class="modal-title">Activity</h2>
      <p class="modal-subtitle">{title}</p>
    </div>
    <button
      type="button"
      class="cui-icon-button"
      aria-label="Close activity modal"
      onclick={onClose}
    >
      <X size={18} aria-hidden="true" />
    </button>
  {/snippet}

  <TitleActivityPanel {controller} inModal {onChanged} />

  {#snippet footer()}
    <Button href={resolve('/arr/history')} variant="ghost" onclick={onClose}
      >All Library History</Button
    >
    <Button href={resolve('/arr/blocklist')} variant="ghost" onclick={onClose}
      >Library Blocklist</Button
    >
    <Button variant="primary" onclick={onClose}>Done</Button>
  {/snippet}
</Modal>
