<!-- Lucian UX/UI Prompt #269 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#269 -->
<!-- Lucian UX/UI Prompt #433 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#433 -->
<script lang="ts">
  import { Trash2, TriangleAlert, X } from 'lucide-svelte';
  import { Button, Modal } from '@media-set/core-ui';
  import type { LibraryKindDto } from '$lib/api/generated/LibraryKindDto';
  import { libraryActions } from './libraryCrud';

  /**
   * Props for DeleteDialog component.
   * @property open - Whether the dialog is visible
   * @property kind - Library kind: 'series' or 'movies'
   * @property id - Library ID
   * @property title - Display title
   * @property onClose - Callback when dialog closes
   * @property onDeleted - Called after the title was removed
   */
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
  let addExclusion = $state(false);
  let confirmInput = $state('');
  let isShaking = $state(false);
  let confirmInputEl = $state<HTMLInputElement | null>(null);
  let lastTypedLen = 0;

  const confirmTarget = $derived(title.trim());
  const targetChars = $derived(Array.from(confirmTarget));
  const requiresNameConfirm = $derived(deleteFiles && targetChars.length > 0);

  const matchedPrefixLen = $derived.by(() => {
    const typed = Array.from(confirmInput);
    let k = 0;
    while (k < typed.length && k < targetChars.length && typed[k] === targetChars[k]) {
      k += 1;
    }
    return k;
  });

  const isNameConfirmed = $derived(!requiresNameConfirm || confirmInput === confirmTarget);

  $effect(() => {
    if (open) {
      deleteFiles = false;
      addExclusion = false;
      confirmInput = '';
      isShaking = false;
      lastTypedLen = 0;
    }
  });

  function handleDeleteFilesChange() {
    confirmInput = '';
    isShaking = false;
    lastTypedLen = 0;
    if (deleteFiles && targetChars.length > 0) {
      queueMicrotask(() => {
        confirmInputEl?.focus({ preventScroll: true });
      });
    }
  }

  function handleConfirmInput(event: Event) {
    const value = (event.currentTarget as HTMLInputElement).value;
    confirmInput = value;
    const typed = Array.from(value);
    let k = 0;
    while (k < typed.length && k < targetChars.length && typed[k] === targetChars[k]) {
      k += 1;
    }
    const reducedMotion =
      typeof window !== 'undefined' &&
      window.matchMedia('(prefers-reduced-motion: reduce)').matches;
    if (typed.length > lastTypedLen && k < typed.length && !reducedMotion) {
      isShaking = false;
      if (confirmInputEl) {
        void confirmInputEl.offsetWidth;
      }
      isShaking = true;
    }
    lastTypedLen = typed.length;
  }

  async function handleDelete() {
    if (!isNameConfirmed || busy) return;
    busy = true;
    const result = await libraryActions.remove(kind, Number(id), title, deleteFiles, addExclusion);
    busy = false;
    if (!result) return;
    onDeleted?.(result.files_removed ?? 0);
    onClose();
  }
</script>

<Modal
  {open}
  {onClose}
  ariaLabel="Remove title from library"
  accent="var(--cui-danger)"
  maxWidth="440px"
>
  {#snippet header()}
    <div class="header-lead">
      <span class="modal-icon danger" aria-hidden="true"
        ><Trash2 size={20} aria-hidden="true" /></span
      >
      <h2 class="modal-title">Remove {kind === 'series' ? 'Series' : 'Movie'} from Library?</h2>
    </div>
    <button type="button" class="close-btn" aria-label="Close" onclick={onClose}>
      <X size={16} aria-hidden="true" />
    </button>
  {/snippet}

  {#if title}
    <p class="title-display">{title}</p>
  {/if}

  <p class="muted-text">
    Flasharr stops tracking this {kind === 'series' ? 'series' : 'movie'}: no more automatic
    searches or upgrades. Files on disk are kept unless you choose to delete them.
  </p>

  <label class="u433-row check-row danger">
    <input
      class="u433-in"
      type="checkbox"
      bind:checked={deleteFiles}
      onchange={handleDeleteFilesChange}
    />
    <span class="u433-cb danger" aria-hidden="true">
      <svg viewBox="0 0 24 24"><path d="m5.5 12.5 4 4 9-9.5" /></svg>
    </span>
    <span>Also delete its files from disk</span>
  </label>

  {#if deleteFiles}
    <div class="danger-callout" role="alert">
      <TriangleAlert size={16} aria-hidden="true" />
      <span>Files will be permanently deleted. This cannot be undone.</span>
    </div>

    {#if requiresNameConfirm}
      <div class="u269-confirm">
        <p class="u269-prompt">Type the exact title below to unlock permanent file deletion:</p>
        <div class="u269-nm" aria-hidden="true">
          {#each targetChars as ch, idx (idx)}
            <span class:is-ok={idx < matchedPrefixLen}>{ch}</span>
          {/each}
        </div>
        <input
          bind:this={confirmInputEl}
          class="u269-in"
          class:is-shake={isShaking}
          class:is-match={isNameConfirmed}
          type="text"
          value={confirmInput}
          oninput={handleConfirmInput}
          onanimationend={() => (isShaking = false)}
          onkeydown={(e) => {
            if (e.key === 'Enter' && isNameConfirmed && !busy) {
              e.preventDefault();
              void handleDelete();
            }
          }}
          aria-label="Type title to confirm permanent file deletion"
          placeholder={confirmTarget}
          autocomplete="off"
          spellcheck="false"
        />
      </div>
    {/if}
  {/if}

  <label class="u433-row check-row">
    <input class="u433-in" type="checkbox" bind:checked={addExclusion} />
    <span class="u433-cb" aria-hidden="true">
      <svg viewBox="0 0 24 24"><path d="m5.5 12.5 4 4 9-9.5" /></svg>
    </span>
    <span>Don’t add it back from watchlists</span>
  </label>

  <p class="hint">
    Adds an import-list exclusion, so a Trakt, TMDB or MDBList sync never re-adds this title.
  </p>

  {#snippet footer()}
    <div class="modal-actions">
      <Button variant="ghost" size="sm" onclick={onClose} disabled={busy}>Cancel</Button>
      <Button
        variant="danger"
        size="sm"
        onclick={handleDelete}
        disabled={busy || !isNameConfirmed}
        loading={busy}
      >
        <Trash2 size={16} aria-hidden="true" />
        {deleteFiles ? 'Remove and Delete Files' : 'Remove from Library'}
      </Button>
    </div>
  {/snippet}
</Modal>

<style>
  .header-lead {
    display: flex;
    align-items: center;
    gap: var(--cui-space-xs);
    min-width: 0;
  }

  .modal-title {
    margin: 0;
    font-family: var(--cui-font-heading);
    font-size: var(--cui-text-base);
    font-weight: 800;
    text-transform: uppercase;
    letter-spacing: 0.04em;
    color: var(--cui-text-primary);
  }

  .modal-icon {
    display: inline-flex;
    flex: none;
    color: var(--cui-primary);
  }

  .modal-icon.danger {
    color: var(--cui-danger);
  }

  .modal-actions {
    display: flex;
    justify-content: flex-end;
    flex-wrap: wrap;
    gap: var(--cui-space-xs);
  }

  .title-display {
    font-family: var(--cui-font-heading);
    font-size: var(--cui-text-base);
    font-weight: 700;
    color: var(--cui-text-primary);
    margin: 0 0 var(--cui-space-xs) 0;
  }

  .check-row {
    display: flex;
    gap: var(--cui-space-sm);
    align-items: center;
    padding: var(--cui-space-xs) var(--cui-space-sm);
    background: var(--cui-surface-1);
    border: 1px solid var(--cui-glass-border);
    color: var(--cui-text-secondary);
    margin: var(--cui-space-sm) 0;
    cursor: pointer;
    -webkit-user-select: none;
    user-select: none;
  }

  .check-row.danger {
    color: var(--cui-danger);
    border-color: color-mix(in srgb, var(--cui-danger) 30%, var(--cui-glass-border));
  }

  /* Lucian #433 bouncy SVG stroke-draw checkbox */
  .u433-in {
    position: absolute;
    width: 1px;
    height: 1px;
    margin: 0;
    opacity: 0;
    pointer-events: none;
  }

  .u433-cb {
    position: relative;
    flex: none;
    width: 22px;
    height: 22px;
    display: grid;
    place-items: center;
    border-radius: var(--cui-radius-control, 8px);
    background: var(--cui-surface-2);
    color: var(--cui-surface-0);
    box-shadow: inset 0 0 0 1.75px color-mix(in srgb, var(--cui-text-primary) 22%, transparent);
    transition:
      background-color var(--cui-duration-fast) var(--cui-ease-emphasized),
      box-shadow var(--cui-duration-fast) var(--cui-ease-emphasized),
      transform var(--cui-duration-instant) var(--cui-ease-emphasized);
  }

  .u433-row:hover .u433-cb {
    box-shadow: inset 0 0 0 1.75px color-mix(in srgb, var(--cui-text-primary) 42%, transparent);
  }

  .u433-row:hover .u433-cb.danger {
    box-shadow: inset 0 0 0 1.75px color-mix(in srgb, var(--cui-danger) 60%, transparent);
  }

  .u433-row:active .u433-cb {
    transform: scale(0.88);
  }

  .u433-cb svg {
    width: 14px;
    height: 14px;
    fill: none;
    stroke: currentColor;
    stroke-width: 3;
    stroke-linecap: round;
    stroke-linejoin: round;
  }

  .u433-cb path {
    stroke-dasharray: 22;
    stroke-dashoffset: 22;
    transition: stroke-dashoffset 0.12s var(--cui-ease-emphasized);
  }

  .u433-in:checked + .u433-cb {
    background: var(--cui-primary);
    box-shadow: inset 0 0 0 1.75px var(--cui-primary);
    animation: u433-bounce 0.5s var(--cui-ease-spring, cubic-bezier(0.34, 1.45, 0.64, 1));
  }

  .u433-in:checked + .u433-cb.danger {
    background: var(--cui-danger);
    box-shadow: inset 0 0 0 1.75px var(--cui-danger);
    color: var(--cui-surface-0);
  }

  .u433-in:checked + .u433-cb path {
    stroke-dashoffset: 0;
    transition: stroke-dashoffset 0.32s var(--cui-ease-emphasized) 0.08s;
  }

  .u433-in:focus-visible + .u433-cb {
    outline: 2px solid var(--cui-primary);
    outline-offset: 2px;
  }

  .u433-in:focus-visible + .u433-cb.danger {
    outline-color: var(--cui-danger);
  }

  @keyframes u433-bounce {
    0% {
      transform: scale(0.8);
    }
    45% {
      transform: scale(1.14);
    }
    100% {
      transform: none;
    }
  }

  .muted-text {
    color: var(--cui-text-secondary);
    font-size: var(--cui-text-sm);
    margin: 0;
  }

  .danger-callout {
    display: flex;
    align-items: center;
    gap: var(--cui-space-xs);
    padding: var(--cui-space-xs) var(--cui-space-sm);
    margin: var(--cui-space-xs) 0;
    background: color-mix(in srgb, var(--cui-danger) 10%, var(--cui-surface-1));
    border: 1px solid color-mix(in srgb, var(--cui-danger) 42%, var(--cui-glass-border));
    color: var(--cui-danger);
    font-size: var(--cui-text-xs);
    font-weight: 700;
  }

  .danger-callout :global(svg) {
    font-size: 1rem;
  }

  /* Lucian #269 type-the-name confirmation */
  .u269-confirm {
    margin: var(--cui-space-xs) 0 var(--cui-space-sm);
    padding: var(--cui-space-sm);
    background: var(--cui-surface-1);
    border: 1px solid color-mix(in srgb, var(--cui-danger) 35%, var(--cui-glass-border));
  }

  .u269-prompt {
    margin: 0;
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
    line-height: 1.45;
  }

  .u269-nm {
    display: block;
    margin-top: var(--cui-space-xs);
    padding: 6px 10px;
    background: var(--cui-surface-2);
    border: 1px solid var(--cui-glass-border);
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-sm);
    font-weight: 800;
    color: var(--cui-text-tertiary);
    white-space: pre-wrap;
    word-break: break-word;
  }

  .u269-nm span {
    transition: color var(--cui-duration-fast) var(--cui-ease-standard);
  }

  .u269-nm span.is-ok {
    color: var(--cui-danger);
  }

  .u269-in {
    display: block;
    width: 100%;
    min-height: var(--cui-touch-min);
    margin-top: var(--cui-space-xs);
    padding: 0 var(--cui-space-sm);
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-input-bg);
    color: var(--cui-text-primary);
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-sm);
    font-weight: 700;
    outline: none;
    transition:
      border-color var(--cui-duration-fast) var(--cui-ease-standard),
      box-shadow var(--cui-duration-fast) var(--cui-ease-standard);
  }

  .u269-in::placeholder {
    color: var(--cui-text-disabled);
    font-weight: 500;
  }

  .u269-in:focus {
    border-color: var(--cui-danger);
    box-shadow: 0 0 0 1px color-mix(in srgb, var(--cui-danger) 45%, transparent);
  }

  .u269-in.is-match {
    border-color: var(--cui-danger);
    background: color-mix(in srgb, var(--cui-danger) 8%, var(--cui-input-bg));
  }

  .u269-in.is-shake {
    animation: u269-sh 0.35s var(--cui-ease-standard);
  }

  @keyframes u269-sh {
    25%,
    75% {
      transform: translateX(-4px);
    }
    50% {
      transform: translateX(4px);
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .u433-in:checked + .u433-cb,
    .u269-in.is-shake {
      animation: none;
    }
  }

  .hint {
    color: var(--cui-text-tertiary);
    font-size: var(--cui-text-xs);
    margin: 0;
  }
</style>
