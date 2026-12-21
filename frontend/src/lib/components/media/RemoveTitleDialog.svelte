<script lang="ts">
  import { ListX, Trash2, X } from 'lucide-svelte';
  import { Button, Modal } from '@media-set/core-ui';
  import { formatDiskSize } from '$lib/stores/arr';
  import { describeRemoveOutcome, titleNoun, type LibraryTitleKind } from './libraryCrud';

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

  const uid = $props.id();
  const deleteId = `${uid}-delete-files`;
  const excludeId = `${uid}-exclude`;

  let deleteFiles = $state(false);
  let addExclusion = $state(false);

  $effect(() => {
    if (!open) {
      deleteFiles = false;
      addExclusion = false;
    }
  });

  const noun = $derived(titleNoun(kind));
  const outcome = $derived(describeRemoveOutcome(kind, { deleteFiles, addExclusion }));
  const sizeText = $derived(
    typeof sizeOnDisk === 'number' && sizeOnDisk > 0 ? formatDiskSize(sizeOnDisk) : null,
  );
  const confirmLabel = $derived(deleteFiles ? `Delete ${noun} and Files` : `Remove ${noun}`);
</script>

<Modal
  {open}
  onClose={onCancel}
  maxWidth="520px"
  accent="var(--cui-danger)"
  ariaLabel={`Remove ${title} from library`}
>
  {#snippet header()}
    <div class="dialog-head">
      <Trash2 size={20} aria-hidden="true" />
      <h2 class="dialog-title">Remove {noun} from Library</h2>
    </div>
    <button type="button" class="close-btn" aria-label="Close" disabled={busy} onclick={onCancel}>
      <X size={20} aria-hidden="true" />
    </button>
  {/snippet}

  <div class="dialog-body">
    <p class="lead">
      <strong>{title}</strong> will no longer be tracked, searched for, or upgraded.
    </p>

    <label class="option" class:is-danger={deleteFiles} for={deleteId}>
      <input id={deleteId} type="checkbox" bind:checked={deleteFiles} disabled={busy} />
      <span class="option-copy">
        <span class="option-title">Also delete video files from disk</span>
        <span class="option-hint">
          {#if sizeText}
            Frees {sizeText}. Deleted files cannot be recovered.
          {:else}
            Deleted files cannot be recovered.
          {/if}
        </span>
      </span>
    </label>

    <label class="option" for={excludeId}>
      <input id={excludeId} type="checkbox" bind:checked={addExclusion} disabled={busy} />
      <span class="option-copy">
        <span class="option-title">Keep watchlist auto-sync from adding it back</span>
        <span class="option-hint">
          Adds an import-list exclusion so TMDB, Trakt or MDBList syncs skip this title.
        </span>
      </span>
    </label>

    <p class="outcome" class:is-danger={deleteFiles} role="status">{outcome}</p>
  </div>

  {#snippet footer()}
    <div class="dialog-actions">
      <Button variant="ghost" size="sm" disabled={busy} onclick={onCancel}>Cancel</Button>
      <Button
        variant="danger"
        size="sm"
        loading={busy}
        disabled={busy}
        onclick={() => onConfirm({ deleteFiles, addExclusion })}
        >{#if deleteFiles}<Trash2 size={16} aria-hidden="true" />{:else}<ListX
            size={16}
            aria-hidden="true"
          />{/if}
        {confirmLabel}</Button
      >
    </div>
  {/snippet}
</Modal>

<style>
  .dialog-head {
    display: flex;
    align-items: center;
    gap: 0.55rem;
    min-width: 0;
  }
  .dialog-head :global(svg) {
    color: var(--cui-danger);
    font-size: 1.25rem;
    flex-shrink: 0;
  }
  .dialog-title {
    margin: 0;
    font-family: var(--cui-font-heading);
    font-size: var(--cui-text-base);
    font-weight: 800;
    color: var(--cui-text-primary);
  }
  .dialog-body {
    display: flex;
    flex-direction: column;
    gap: 0.85rem;
  }
  .lead {
    margin: 0;
    font-size: var(--cui-text-sm);
    line-height: 1.5;
    color: var(--cui-text-secondary);
  }
  .lead strong {
    color: var(--cui-text-primary);
  }
  .option {
    display: flex;
    align-items: flex-start;
    gap: 0.65rem;
    padding: 0.7rem 0.8rem;
    border-radius: var(--cui-radius-control, 8px);
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-input-bg);
    cursor: pointer;
  }
  .option.is-danger {
    border-color: color-mix(in srgb, var(--cui-danger) 45%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-danger) 7%, var(--cui-input-bg));
  }
  .option input {
    margin-top: 2px;
    width: 18px;
    height: 18px;
    accent-color: var(--cui-danger);
    flex-shrink: 0;
  }
  .option input:focus-visible {
    outline: 2px solid var(--cui-primary);
    outline-offset: 2px;
  }
  .option-copy {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  .option-title {
    font-size: var(--cui-text-sm);
    font-weight: 700;
    color: var(--cui-text-primary);
  }
  .option-hint {
    font-size: var(--cui-text-xs);
    line-height: 1.4;
    color: var(--cui-text-secondary);
  }
  .outcome {
    margin: 0;
    padding: 0.6rem 0.75rem;
    border-radius: var(--cui-radius-control, 8px);
    background: var(--cui-surface-2);
    border: 1px solid var(--cui-glass-border);
    font-size: var(--cui-text-xs);
    line-height: 1.45;
    color: var(--cui-text-secondary);
  }
  .outcome.is-danger {
    color: var(--cui-text-primary);
    border-color: color-mix(in srgb, var(--cui-danger) 40%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-danger) 9%, var(--cui-surface-2));
  }
  .dialog-actions {
    display: flex;
    justify-content: flex-end;
    flex-wrap: wrap;
    gap: 0.6rem;
    width: 100%;
  }
</style>
