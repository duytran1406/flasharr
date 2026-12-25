<!-- Lucian UX/UI Prompt #269 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#269 -->
<!-- Lucian UX/UI Prompt #336 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#336 -->
<script lang="ts" module>
  export type ModalSize = 'sm' | 'md' | 'lg' | 'xl' | 'full';
  export type ModalSurface = 'accent' | 'flat';
  export type ModalPresentation = 'dialog' | 'sheet';
</script>

<script lang="ts">
  import type { Snippet } from 'svelte';
  import { isTopModal, notifyModalTopLayer, popModal, pushModal } from '../utils/modalStack';

  interface Props {
    open: boolean;
    onClose: () => void;
    /** Preset modal width. Overridden if maxWidth is explicitly supplied. */
    size?: ModalSize;
    /** Surface style: 'accent' (standard Obsidian header catchlight) or 'flat' (quiet frame for Smart Search). */
    surface?: ModalSurface;
    /** 'dialog' (centered) or 'sheet' (bottom sheet on mobile <= 767px). */
    presentation?: ModalPresentation;
    /** Built-in header title (used when header snippet is omitted). */
    title?: string;
    /** Optional built-in header subtitle (used when header snippet is omitted). */
    subtitle?: string;
    /** Show the built-in 44px close button when using title/subtitle header. */
    showClose?: boolean;
    /** Panel max-width (any CSS length). */
    maxWidth?: string;
    /** Panel max-height (any CSS length). */
    maxHeight?: string;
    /** Accent color used for the header border / focus ring. */
    accent?: string;
    ariaLabel?: string;
    /** Remove the default body padding. */
    noPad?: boolean;
    header?: Snippet;
    children?: Snippet;
    footer?: Snippet;
  }

  const SIZE_MAP: Record<ModalSize, string> = {
    sm: '440px',
    md: '560px',
    lg: '720px',
    xl: '960px',
    full: 'calc(100% - 32px)',
  };

  let {
    open,
    onClose,
    size,
    surface = 'accent',
    presentation = 'dialog',
    title,
    subtitle,
    showClose = true,
    maxWidth,
    maxHeight = '88dvh',
    accent = 'var(--cui-primary)',
    ariaLabel,
    noPad = false,
    header,
    children,
    footer,
  }: Props = $props();

  const modalId = Symbol('cui-modal');
  let dialogEl = $state<HTMLDialogElement>();
  let pressedOutside = false;

  const resolvedMaxWidth = $derived(maxWidth ?? (size ? SIZE_MAP[size] : '900px'));
  const resolvedAriaLabel = $derived(ariaLabel ?? title ?? 'Dialog');

  function tabStops(dlg: HTMLDialogElement) {
    return Array.from(
      dlg.querySelectorAll<HTMLElement>(
        'a[href], button, input, select, textarea, summary, [tabindex]',
      ),
    ).filter(
      (el) =>
        el.tabIndex >= 0 &&
        !el.matches(':disabled') &&
        !el.closest('[hidden], [inert]') &&
        el.getClientRects().length > 0 &&
        getComputedStyle(el).visibility === 'visible',
    );
  }

  function close() {
    if (!isTopModal(modalId)) return;
    onClose();
  }

  function isPointerOutside(e: PointerEvent, dlg: HTMLDialogElement): boolean {
    const r = dlg.getBoundingClientRect();
    return e.clientX < r.left || e.clientX > r.right || e.clientY < r.top || e.clientY > r.bottom;
  }

  function handlePointerDown(e: PointerEvent) {
    if (!dialogEl || e.target !== dialogEl || !isTopModal(modalId)) {
      pressedOutside = false;
      return;
    }
    pressedOutside = isPointerOutside(e, dialogEl);
  }

  function handlePointerUp(e: PointerEvent) {
    if (!dialogEl || e.target !== dialogEl || !isTopModal(modalId)) {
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

  function handleKeydown(e: KeyboardEvent) {
    const dlg = dialogEl;
    if (!dlg || e.key !== 'Tab' || e.defaultPrevented || !isTopModal(modalId)) return;
    const focusables = tabStops(dlg);
    if (focusables.length === 0) {
      e.preventDefault();
      dlg.focus();
      return;
    }
    const first = focusables[0];
    const last = focusables[focusables.length - 1];
    const active = document.activeElement;
    if (e.shiftKey && (active === first || active === dlg)) {
      e.preventDefault();
      last.focus();
    } else if (!e.shiftKey && active === last) {
      e.preventDefault();
      first.focus();
    }
  }

  $effect(() => {
    const dlg = dialogEl;
    if (!open || !dlg) return;

    const returnFocusEl =
      document.activeElement instanceof HTMLElement ? document.activeElement : null;
    pushModal(modalId);

    if (typeof dlg.showModal === 'function' && !dlg.open) {
      dlg.showModal();
      notifyModalTopLayer();
    }

    // showModal() often lands on the header close button before the form.
    const active = document.activeElement;
    if (active === dlg || active?.matches('.modal-header-content button:not([autofocus])')) {
      tabStops(dlg)
        .find((el) => el.matches('.modal-body :is(input, select, textarea):not([readonly])'))
        ?.focus();
    }

    return () => {
      popModal(modalId);
      if (typeof dlg.close === 'function' && dlg.open) {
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
    class:modal-surface-flat={surface === 'flat'}
    class:modal-presentation-sheet={presentation === 'sheet'}
    data-surface={surface}
    data-presentation={presentation}
    aria-modal="true"
    aria-label={resolvedAriaLabel}
    tabindex="-1"
    style="--modal-accent: {accent}; --modal-max-width: {resolvedMaxWidth}; --modal-max-height: {maxHeight};"
    oncancel={handleCancel}
    onkeydown={handleKeydown}
    onpointerdown={handlePointerDown}
    onpointerup={handlePointerUp}
  >
    {#if presentation === 'sheet'}
      <div class="sheet-handle-wrap" aria-hidden="true">
        <span class="sheet-handle"></span>
      </div>
    {/if}

    {#if header}
      <div class="modal-header-banner">
        <div class="modal-header-content">
          {@render header()}
        </div>
      </div>
    {:else if title}
      <div class="modal-header-banner">
        <div class="modal-header-content">
          <div class="modal-header-text">
            <h2 class="modal-title">{title}</h2>
            {#if subtitle}
              <p class="modal-subtitle">{subtitle}</p>
            {/if}
          </div>
          {#if showClose}
            <button
              type="button"
              class="cui-icon-button close-btn"
              aria-label="Close {resolvedAriaLabel}"
              onclick={close}
            >
              <svg
                width="18"
                height="18"
                viewBox="0 0 24 24"
                fill="none"
                stroke="currentColor"
                stroke-width="2"
                stroke-linecap="round"
                aria-hidden="true"
              >
                <path d="M18 6 6 18M6 6l12 12" />
              </svg>
            </button>
          {/if}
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
  dialog.modal-panel::backdrop {
    background: color-mix(in srgb, var(--cui-surface-0) 82%, transparent);
    overscroll-behavior: contain;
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
      var(--modal-max-height, 88dvh),
      calc(
        100dvh - (2 * var(--cui-space-lg)) - env(safe-area-inset-top, 0px) -
          env(safe-area-inset-bottom, 0px)
      )
    );
    background: linear-gradient(
      160deg,
      var(--cui-surface-3),
      var(--cui-surface-2) 60%,
      var(--cui-surface-1)
    );
    border: 1px solid color-mix(in srgb, var(--modal-accent) 22%, var(--cui-glass-border));
    border-top-color: color-mix(in srgb, var(--modal-accent) 62%, transparent);
    border-radius: var(--cui-radius-card);
    overflow: hidden;
    box-shadow:
      var(--cui-shadow-glass),
      0 0 40px color-mix(in srgb, var(--modal-accent) 12%, transparent);
  }

  dialog.modal-panel[open]:not(.modal-surface-flat) {
    --modal-edge: color-mix(in srgb, var(--modal-accent) 48%, var(--cui-glass-border));
    border-radius: 0;
    clip-path: var(--cui-chamfer-lg);
    background:
      linear-gradient(135deg, var(--modal-edge) 0 9.8px, transparent 10.1px),
      linear-gradient(315deg, var(--modal-edge) 0 9.8px, transparent 10.1px),
      linear-gradient(
        160deg,
        var(--cui-surface-3),
        var(--cui-surface-2) 60%,
        var(--cui-surface-1)
      );
    background-origin: border-box;
  }

  /* Flat Obsidian surface for focused full-bleed modals like Smart Search. */
  dialog.modal-panel.modal-surface-flat[open] {
    background: var(--cui-surface-1);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-card);
    box-shadow: var(--cui-shadow-overlay);
  }

  .modal-surface-flat .modal-header-banner {
    background: var(--cui-surface-1);
    border-bottom: 1px solid var(--cui-line);
  }

  /* #269 entrance only. Native dismissal restores focus immediately. */
  @media (prefers-reduced-motion: no-preference) {
    dialog.modal-panel[open] {
      transition:
        transform 0.35s var(--cui-ease-spring-glide),
        opacity 0.2s var(--cui-ease-out);
    }
    dialog.modal-panel::backdrop {
      transition: opacity 0.3s var(--cui-ease-out);
    }
    @starting-style {
      dialog.modal-panel[open] {
        transform: translateY(16px) scale(0.96);
        opacity: 0;
      }
      dialog.modal-panel::backdrop {
        opacity: 0;
      }
    }
  }

  /* ── Sheet drag handle (mobile only) ── */
  .sheet-handle-wrap {
    display: none;
    justify-content: center;
    padding-top: var(--cui-space-xs);
    touch-action: none;
    flex-shrink: 0;
  }
  .sheet-handle {
    width: 36px;
    height: 4px;
    border-radius: var(--cui-radius-full);
    background: var(--cui-line-strong);
  }

  /* ── Header ── */
  .modal-header-banner {
    position: relative;
    flex-shrink: 0;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--cui-space-md);
    padding: var(--cui-space-md) var(--cui-space-lg);
    border-bottom: 1px solid color-mix(in srgb, var(--modal-accent) 18%, var(--cui-glass-border));
    background:
      radial-gradient(
          circle,
          color-mix(in srgb, var(--modal-accent) 8%, transparent) 1px,
          transparent 1px
        )
        center / 7px 7px,
      linear-gradient(
        160deg,
        color-mix(in srgb, var(--modal-accent) 16%, transparent),
        transparent
      );
  }

  .modal-header-content {
    position: relative;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--cui-space-md);
    min-width: 0;
    flex: 1;
  }

  .modal-header-text {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
    overflow-wrap: anywhere;
  }

  :global(.modal-title) {
    margin: 0;
    font-family: var(--cui-font-heading);
    font-size: var(--cui-text-xl);
    font-weight: 700;
    line-height: 1.2;
    letter-spacing: -0.015em;
    text-wrap: balance;
    color: var(--cui-text-primary);
  }

  :global(.modal-subtitle) {
    margin: 0;
    font-family: var(--cui-font-body);
    font-size: var(--cui-text-sm);
    line-height: 1.45;
    color: var(--cui-text-secondary);
  }

  /* Close button rendered natively or by consumers inside the header snippet */
  :global(.modal-header-content .close-btn) {
    flex-shrink: 0;
    display: flex;
    align-items: center;
    justify-content: center;
    min-width: var(--cui-touch-min);
    min-height: var(--cui-touch-min);
    width: var(--cui-touch-min);
    height: var(--cui-touch-min);
    border-radius: var(--cui-radius-tag);
    background: transparent;
    border: 1px solid transparent;
    color: var(--cui-text-secondary);
    cursor: pointer;
    padding: 0;
    transition:
      background var(--cui-duration-fast) var(--cui-ease-out),
      color var(--cui-duration-fast) var(--cui-ease-out),
      border-color var(--cui-duration-fast) var(--cui-ease-out);
  }

  @media (hover: hover) {
    :global(.modal-header-content .close-btn:hover) {
      background: var(--cui-surface-hover);
      color: var(--cui-text-primary);
    }
  }

  :global(.modal-header-content .close-btn:focus-visible) {
    outline: var(--cui-focus-ring);
    outline-offset: var(--cui-focus-offset);
  }

  /* ── Body / footer ── */
  .modal-body {
    flex: 1;
    overflow-y: auto;
    overscroll-behavior: contain;
    scrollbar-gutter: stable;
    padding: var(--cui-space-lg);
    min-height: 0;
  }

  .modal-body.no-pad {
    padding: 0;
  }

  .modal-footer {
    display: flex;
    align-items: center;
    justify-content: flex-end;
    flex-wrap: wrap;
    gap: var(--cui-space-sm);
    padding: var(--cui-space-md) var(--cui-space-lg);
    border-top: 1px solid var(--cui-glass-border);
    flex-shrink: 0;
  }

  .modal-footer :global(button:not(.cui-icon-button):not(.close-btn)) {
    min-height: var(--cui-control-height);
  }

  /* ── Mobile ── */
  @media (max-width: 767px) {
    dialog.modal-panel[open] {
      max-height: calc(
        100dvh - 2rem - env(safe-area-inset-top, 0px) - env(safe-area-inset-bottom, 0px)
      );
      width: calc(100% - 2rem - env(safe-area-inset-left, 0px) - env(safe-area-inset-right, 0px));
    }

    dialog.modal-panel.modal-presentation-sheet[open] {
      inset: auto 0 0 0;
      margin: 0;
      width: 100%;
      max-width: 100%;
      max-height: min(var(--modal-max-height, 88dvh), calc(100dvh - 24px));
      border-radius: var(--cui-radius-xl) var(--cui-radius-xl) 0 0;
      clip-path: none;
      padding-bottom: env(safe-area-inset-bottom, 0px);
    }

    .modal-presentation-sheet .sheet-handle-wrap {
      display: flex;
    }

    @media (prefers-reduced-motion: no-preference) {
      @starting-style {
        dialog.modal-panel.modal-presentation-sheet[open] {
          transform: translateY(100%);
          opacity: 1;
        }
      }
    }

    .modal-header-banner {
      padding: var(--cui-space-md);
    }

    .modal-body:not(.no-pad) {
      padding: var(--cui-space-md);
    }

    .modal-footer {
      padding: var(--cui-space-md);
    }

    .modal-footer :global(button) {
      min-height: var(--cui-touch-min);
    }
  }

  /* ── Scrollbar ── */
  .custom-scrollbar::-webkit-scrollbar {
    width: 5px;
  }

  .custom-scrollbar::-webkit-scrollbar-track {
    background: transparent;
  }

  .custom-scrollbar::-webkit-scrollbar-thumb {
    background: var(--cui-line-strong);
    border-radius: var(--cui-radius-sm);
  }

  .custom-scrollbar::-webkit-scrollbar-thumb:hover {
    background: var(--cui-text-tertiary);
  }
</style>
