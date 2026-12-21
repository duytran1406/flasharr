<script lang="ts">
  import { tick, type Snippet } from "svelte";

  interface Props {
    open: boolean;
    onClose: () => void;
    /** Panel max-width (any CSS length) */
    maxWidth?: string;
    /** Panel max-height (any CSS length) */
    maxHeight?: string;
    /** Accent color used for the header banner / border glow */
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
        <div class="banner-dot-grid" aria-hidden="true"></div>
        <div class="banner-vignette" aria-hidden="true"></div>
        <div class="banner-glow" aria-hidden="true"></div>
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
    backdrop-filter: blur(14px);
    -webkit-backdrop-filter: blur(14px);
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
    background: var(--cui-glass-heavy);
    backdrop-filter: blur(24px);
    -webkit-backdrop-filter: blur(24px);
    border: 1px solid
      color-mix(
        in srgb,
        var(--modal-accent, var(--cui-primary)) 22%,
        var(--cui-glass-border)
      );
    border-radius: 0;
    overflow: hidden;
    box-shadow:
      var(--cui-shadow-glass),
      0 0 40px
        color-mix(
          in srgb,
          var(--modal-accent, var(--cui-primary)) 12%,
          transparent
        );
    animation: modal-slide-up var(--cui-duration-base)
      var(--cui-ease-emphasized) both;
  }

  @keyframes modal-slide-up {
    from {
      opacity: 0;
      transform: translateY(14px) scale(0.98);
    }
    to {
      opacity: 1;
      transform: translateY(0) scale(1);
    }
  }

  /* ── Header banner ── */
  .modal-header-banner {
    position: relative;
    flex-shrink: 0;
    background: linear-gradient(
      160deg,
      color-mix(
          in srgb,
          var(--modal-accent, var(--cui-primary)) 18%,
          var(--cui-surface-3)
        )
        0%,
      color-mix(
          in srgb,
          var(--modal-accent, var(--cui-primary)) 10%,
          var(--cui-surface-2)
        )
        55%,
      var(--cui-surface-2) 100%
    );
    border-bottom: 1px solid
      color-mix(
        in srgb,
        var(--modal-accent, var(--cui-primary)) 18%,
        var(--cui-glass-border)
      );
    overflow: hidden;
  }

  .banner-dot-grid {
    position: absolute;
    inset: 0;
    background-image: radial-gradient(
      circle,
      var(--modal-accent, var(--cui-primary)) 1px,
      transparent 1px
    );
    background-size: 8px 8px;
    pointer-events: none;
    z-index: 0;
    opacity: 0.04;
    mask-image: linear-gradient(to left, black 0%, transparent 70%);
    -webkit-mask-image: linear-gradient(to left, black 0%, transparent 70%);
  }

  .banner-vignette {
    position: absolute;
    inset: 0;
    background: radial-gradient(
      ellipse 70% 120% at 50% 0%,
      color-mix(
          in srgb,
          var(--modal-accent, var(--cui-primary)) 8%,
          transparent
        )
        0%,
      transparent 70%
    );
    pointer-events: none;
    z-index: 1;
  }

  .banner-glow {
    position: absolute;
    top: -20px;
    left: 50%;
    transform: translateX(-50%);
    width: 60%;
    height: 60px;
    background: var(--modal-accent, var(--cui-primary));
    filter: blur(32px);
    opacity: 0.12;
    pointer-events: none;
    z-index: 1;
  }

  /* accent hairline along the top edge */
  .modal-header-banner::before {
    content: "";
    position: absolute;
    top: 0;
    left: 0;
    right: 0;
    height: 2px;
    background: linear-gradient(
      90deg,
      transparent 0%,
      var(--modal-accent, var(--cui-primary)) 25%,
      color-mix(
          in srgb,
          var(--modal-accent, var(--cui-primary)) 70%,
          var(--cui-text-primary)
        )
        50%,
      var(--modal-accent, var(--cui-primary)) 75%,
      transparent 100%
    );
    z-index: 3;
  }

  .modal-header-content {
    position: relative;
    z-index: 2;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 1rem;
    padding: 1.1rem 1.75rem 1rem;
    overflow-wrap: anywhere;
  }

  /* ── Body / footer ── */
  .modal-body {
    flex: 1;
    overflow-y: auto;
    overscroll-behavior: contain;
    padding: 1.5rem 1.75rem;
    min-height: 0;
  }

  .modal-body.no-pad {
    padding: 0;
  }

  .modal-footer {
    padding: 1rem 1.75rem 1.25rem;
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
      padding: 1rem 1.25rem 0.9rem;
    }

    .modal-body {
      padding: 1.25rem;
    }

    .modal-footer {
      padding: 0.85rem 1.25rem 1rem;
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
