<script lang="ts">
  import { ListPlus, X } from 'lucide-svelte';
  import { Modal } from '@media-set/core-ui';
  import LibraryAddPanel from './LibraryAddPanel.svelte';
  import { titleNoun, type LibraryTitleKind } from './libraryCrud';

  interface Props {
    open: boolean;
    kind: LibraryTitleKind;
    title: string;
    tmdbId?: number | null;
    tvdbId?: number | null;
    onClose: () => void;
    onAdded: (libraryId: number | null) => void | Promise<void>;
  }

  let { open, kind, title, tmdbId = null, tvdbId = null, onClose, onAdded }: Props = $props();

  const noun = $derived(titleNoun(kind));

  async function handleAdded(libraryId: number | null) {
    await onAdded(libraryId);
    onClose();
  }
</script>

<Modal {open} {onClose} maxWidth="540px" ariaLabel={`Add ${title} to library`}>
  {#snippet header()}
    <div class="header-lead">
      <span class="modal-icon" aria-hidden="true"><ListPlus size={20} aria-hidden="true" /></span>
      <div class="header-copy">
        <h2 class="modal-title">Add {noun} to Library</h2>
        <p class="modal-subtitle">{title}</p>
      </div>
    </div>
    <button type="button" class="close-btn" aria-label="Close add dialog" onclick={onClose}>
      <X size={20} aria-hidden="true" />
    </button>
  {/snippet}

  <LibraryAddPanel
    {kind}
    {title}
    {tmdbId}
    {tvdbId}
    inModal
    onCancel={onClose}
    onAdded={handleAdded}
  />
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
</style>
