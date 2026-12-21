<script lang="ts">
  import { ArrowRight, SlidersHorizontal, Trash2, X } from 'lucide-svelte';
  import { resolve } from '$app/paths';
  import { Button, Modal } from '@media-set/core-ui';
  import LibraryManagePanel from './LibraryManagePanel.svelte';
  import type { LibraryTitleController } from './libraryTitleController.svelte';

  interface Props {
    open: boolean;
    controller: LibraryTitleController;
    title: string;
    seasons?: number[];
    onClose: () => void;
    onRequestDelete?: () => void;
    onFilesChanged?: () => void;
  }

  let {
    open,
    controller,
    title,
    seasons = [],
    onClose,
    onRequestDelete,
    onFilesChanged,
  }: Props = $props();

  const isSeries = $derived(controller.kind === 'series');
</script>

<Modal
  {open}
  {onClose}
  maxWidth="680px"
  ariaLabel={`Edit ${isSeries ? 'series' : 'movie'} settings for ${title}`}
>
  {#snippet header()}
    <div class="header-lead">
      <span class="modal-icon" aria-hidden="true"
        ><SlidersHorizontal size={20} aria-hidden="true" /></span
      >
      <div class="header-copy">
        <h2 class="modal-title">Edit {isSeries ? 'Series' : 'Movie'} Settings</h2>
        <p class="modal-subtitle">{title}</p>
      </div>
    </div>
    <button type="button" class="close-btn" aria-label="Close settings modal" onclick={onClose}>
      <X size={20} aria-hidden="true" />
    </button>
  {/snippet}

  <LibraryManagePanel {controller} {title} {seasons} layout="grid" {onFilesChanged} />

  {#snippet footer()}
    <div class="footer-row">
      <div class="footer-left">
        {#if onRequestDelete}
          <Button
            variant="ghost"
            size="sm"
            accent="var(--cui-danger)"
            onclick={() => {
              onClose();
              onRequestDelete();
            }}
            ><Trash2 size={16} aria-hidden="true" />
            Remove from Library…
          </Button>
        {/if}
      </div>

      <div class="footer-right">
        <a href={resolve('/arr/settings')} class="global-link" onclick={onClose}>
          Global Profiles &amp; Folders <ArrowRight size={16} aria-hidden="true" />
        </a>
        <Button variant="primary" size="sm" onclick={onClose}>Done</Button>
      </div>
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
  .footer-left,
  .footer-right {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 0.75rem;
  }
  .global-link {
    font-family: var(--cui-font-mono);
    font-size: 0.72rem;
    font-weight: 700;
    color: var(--cui-primary);
    text-decoration: none;
  }
  @media (hover: hover) {
    .global-link:hover {
      text-decoration: underline;
    }
  }
</style>
