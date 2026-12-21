<script lang="ts">
  import { tick, type Snippet } from "svelte";

  interface Props {
    open: boolean;
    onClose: () => void;
    /** Panel max-width (any CSS length) */
    maxWidth?: string;
    /** Panel max-height (any CSS length) */
    maxHeight?: string;
    /** Accent color for the modal header */
    accent?: string;
    ariaLabel?: string;
    /** Remove the default body padding */
    noPad?: boolean;
    header?: Snippet;
    children?: Snippet;
    footer?: Snippet;
  }

  let {
    open,
    onClose,
    maxWidth = "900px",
    maxHeight = "88vh",
    accent = "var(--cui-primary)",
    ariaLabel = "Dialog",
    noPad = false,
    header,
    children,
    footer,
  }: Props = $props();

  let dialogEl = $state<HTMLDialogElement>();
  let pressedOutside = false;

  const FOCUSABLE = [
    "[autofocus]:not([disabled])",
    "a[href]",
    "button:not([disabled])",
    "input:not([disabled])",
    "select:not([disabled])",
    "textarea:not([disabled])",
    "[tabindex]:not([tabindex='-1'])",
  ].join(",");

  function close() {
    onClose();
  }

  function isPointerOutside(e: PointerEvent, dlg: HTMLDialogElement): boolean {
    const r = dlg.getBoundingClientRect();
    return (
      e.clientX < r.left ||
      e.clientX > r.right ||
      e.clientY < r.top ||
      e.clientY > r.bottom
    );
  }

  function handlePointerDown(e: PointerEvent) {
    if (!dialogEl || e.target !== dialogEl) {
      pressedOutside = false;
      return;
    }
    pressedOutside = isPointerOutside(e, dialogEl);
  }

  function handlePointerUp(e: PointerEvent) {
    if (!dialogEl || e.target !== dialogEl) {
      pressedOutside = false;
      return;
    }
    if (pressedOutside && isPointerOutside(e, dialogEl)) {
      pressedOutside = false;
      close();
    }
  }

  function handleCancel(e: Event) {
    e.preventDefault();
    close();
  }

  $effect(() => {
    const dlg = dialogEl;
    if (!open || !dlg) return;

    const returnFocusEl =
      document.activeElement instanceof HTMLElement
        ? document.activeElement
        : null;

    if (typeof dlg.showModal === "function" && !dlg.open) {
      dlg.showModal();
    }

    tick().then(() => {
      if (!dlg.contains(document.activeElement)) {
        const firstFocusable = dlg.querySelector<HTMLElement>(FOCUSABLE);
        (firstFocusable ?? dlg).focus();
      }
    });

    return () => {
      if (typeof dlg.close === "function" && dlg.open) {
        dlg.close();
      }
      if (returnFocusEl && returnFocusEl.isConnected) {
        returnFocusEl.focus();
      }
    };
  });
</script>

{#if open}
  <dialog
    bind:this={dialogEl}
    class="modal-panel"
    aria-modal="true"
    aria-label={ariaLabel}
    tabindex="-1"
    style="--modal-accent: {accent}; --modal-max-width: {maxWidth}; --modal-max-height: {maxHeight};"
    oncancel={handleCancel}
    onpointerdown={handlePointerDown}
    onpointerup={handlePointerUp}
  >
    {#if header}
      <div class="modal-header-banner">
        <div class="modal-header-content">
          {@render header()}
        </div>
      </div>
    {/if}

    <div class="modal-body custom-scrollbar" class:no-pad={noPad}>
      {#if children}
        {@render children()}
      {/if}
    </div>

    {#if footer}
      <div class="modal-footer">
        {@render footer()}
      </div>
    {/if}
  </dialog>
{/if}

<style>
  @keyframes modal-fade-in {
    from {
      opacity: 0;
    }
    to {
      opacity: 1;
    }
  }

  dialog.modal-panel::backdrop {
    background: color-mix(in srgb, var(--cui-surface-0) 82%, transparent);
    backdrop-filter: blur(6px);
    -webkit-backdrop-filter: blur(6px);
    overflow: hidden;
    overscroll-behavior: contain;
    animation: modal-fade-in var(--cui-duration-fast) var(--cui-ease-standard)
      both;
  }

  dialog.modal-panel {
    padding: 0;
    color: var(--cui-text-primary);
  }

  dialog.modal-panel:modal {
    overscroll-behavior: contain;
  }

  dialog.modal-panel[open] {
    position: fixed;
    inset: 0;
    margin: auto;
    display: flex;
    flex-direction: column;
    width: min(
      var(--modal-max-width, 900px),
      calc(
        100% - (2 * var(--cui-space-lg)) - env(safe-area-inset-left, 0px) -
          env(safe-area-inset-right, 0px)
      )
    );
    max-width: var(--modal-max-width, 900px);
    max-height: min(
      var(--modal-max-height, 88vh),
      calc(
        100dvh - (2 * var(--cui-space-lg)) - env(safe-area-inset-top, 0px) -
          env(safe-area-inset-bottom, 0px)
      )
    );
    background: var(--cui-surface-2);
    border: 1px solid var(--ux-line-2);
    border-radius: var(--cui-radius-card);
    overflow: hidden;
    box-shadow: var(--cui-shadow-glass);
    animation: modal-slide-up var(--cui-duration-base)
      var(--cui-ease-emphasized) both;
  }

  @keyframes modal-slide-up {
    from {
      opacity: 0;
      transform: translateY(8px);
    }
    to {
      opacity: 1;
      transform: translateY(0);
    }
  }

  .modal-header-banner {
    flex: none;
    background: color-mix(
      in srgb,
      var(--modal-accent) 4%,
      var(--cui-surface-2)
    );
    border-bottom: 1px solid var(--cui-glass-border);
  }

  .modal-header-content {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--cui-space-md);
    padding: var(--cui-space-sm) var(--cui-space-lg);
    overflow-wrap: anywhere;
  }

  /* ── Body / footer ── */
  .modal-body {
    flex: 1;
    overflow-y: auto;
    overscroll-behavior: contain;
    padding: var(--cui-space-lg);
    min-height: 0;
  }

  .modal-body.no-pad {
    padding: 0;
  }

  .modal-footer {
    padding: var(--cui-space-md) var(--cui-space-lg);
    border-top: 1px solid var(--cui-glass-border);
    flex-shrink: 0;
  }

  /* Close button rendered by consumers inside the header snippet */
  :global(.modal-header-content .close-btn) {
    flex-shrink: 0;
    display: flex;
    align-items: center;
    justify-content: center;
    width: var(--cui-touch-min);
    height: var(--cui-touch-min);
    border-radius: var(--cui-radius-control, 8px);
    background: var(--cui-surface-hover);
    border: 1px solid var(--cui-glass-border);
    color: var(--cui-text-secondary);
    cursor: pointer;
    transition:
      background var(--cui-duration-fast) var(--cui-ease-standard),
      color var(--cui-duration-fast) var(--cui-ease-standard),
      border-color var(--cui-duration-fast) var(--cui-ease-standard);
    padding: 0;
  }

  @media (hover: hover) {
    :global(.modal-header-content .close-btn:hover) {
      background: var(--cui-surface-active);
      color: var(--cui-text-primary);
      border-color: var(--cui-glass-border-active);
    }
  }

  :global(.modal-header-content .close-btn .material-icons) {
    font-size: 1.1rem;
    line-height: 1;
  }

  /* ── Mobile ── */
  @media (max-width: 767px) {
    dialog.modal-panel[open] {
      max-height: calc(
        100dvh - 2rem - env(safe-area-inset-top, 0px) -
          env(safe-area-inset-bottom, 0px)
      );
      width: calc(
        100% - 2rem - env(safe-area-inset-left, 0px) -
          env(safe-area-inset-right, 0px)
      );
    }

    .modal-header-content {
      padding: var(--cui-space-xs) var(--cui-space-md);
    }

    .modal-body {
      padding: var(--cui-space-md);
    }

    .modal-footer {
      padding: var(--cui-space-sm) var(--cui-space-md);
    }

    .modal-footer :global(*) {
      flex-wrap: wrap;
    }

    .modal-footer :global(button) {
      min-height: var(--cui-touch-min);
    }
  }

  /* ── Scrollbar ── */
  .custom-scrollbar {
    --modal-scrollbar-thumb: var(--cui-glass-border);
    scrollbar-width: thin;
    scrollbar-color: var(--modal-scrollbar-thumb) transparent;
  }

  @supports not (scrollbar-color: auto) {
    .custom-scrollbar {
      scrollbar-width: auto;
    }

    .custom-scrollbar::-webkit-scrollbar {
      width: 5px;
    }

    .custom-scrollbar::-webkit-scrollbar-track {
      background: transparent;
    }

    .custom-scrollbar::-webkit-scrollbar-thumb {
      background: var(--modal-scrollbar-thumb);
      border-radius: 0;
    }

    .custom-scrollbar::-webkit-scrollbar-thumb:hover {
      background: color-mix(
        in srgb,
        var(--cui-primary) 40%,
        var(--cui-glass-border)
      );
    }
  }
</style>
