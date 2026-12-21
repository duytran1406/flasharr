<script lang="ts">
  import { History, X } from 'lucide-svelte';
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
    <div class="header-lead">
      <span class="modal-icon" aria-hidden="true"><History size={20} aria-hidden="true" /></span>
      <div class="header-copy">
        <h2 class="modal-title">Activity · History &amp; Blocklist</h2>
        <p class="modal-subtitle">{title}</p>
      </div>
    </div>
    <button type="button" class="close-btn" aria-label="Close activity modal" onclick={onClose}>
      <X size={20} aria-hidden="true" />
    </button>
  {/snippet}

  <TitleActivityPanel {controller} inModal {onChanged} />

  {#snippet footer()}
    <div class="footer-row">
      <div class="global-links">
        <a href={resolve('/arr/history')} class="ops-link" onclick={onClose}>
          All Library History →
        </a>
        <a href={resolve('/arr/blocklist')} class="ops-link" onclick={onClose}>
          Library Blocklist →
        </a>
      </div>
      <Button variant="primary" size="sm" onclick={onClose}>Done</Button>
    </div>
  {/snippet}
</Modal>

<style>
  .header-lead {
    display: flex;
    align-items: center;
    gap: 0.7rem;
    min-width: 0;
  }
  .modal-icon {
    color: var(--cui-primary);
    font-size: 1.35rem;
    flex-shrink: 0;
  }
  .header-copy {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  .modal-title {
    margin: 0;
    font-family: var(--cui-font-heading);
    font-size: var(--cui-text-base);
    font-weight: 800;
    color: var(--cui-text-primary);
  }
  .modal-subtitle {
    margin: 0;
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .footer-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 0.75rem;
    width: 100%;
  }
  .global-links {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 1rem;
  }
  .ops-link {
    font-family: var(--cui-font-mono);
    font-size: 0.72rem;
    font-weight: 700;
    color: var(--cui-primary);
    text-decoration: none;
  }
  @media (hover: hover) {
    .ops-link:hover {
      text-decoration: underline;
    }
  }
</style>
