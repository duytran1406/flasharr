<!-- Lucian UX/UI Prompt #076 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#076 -->
<script lang="ts" module>
  // A warm hand-off across adjacent controls, without mounting a second overlay.
  let current: { tip: HTMLDivElement; dismiss: () => void } | undefined;
  let warmUntil = 0;
</script>

<script lang="ts">
  import { onMount, type Snippet } from 'svelte';

  interface Props {
    /** Bubble text, shown above (or below) the trigger on hover / focus */
    text: string;
    /** Optional keyboard shortcut pill shown beside the label (#076) */
    shortcut?: string;
    /** Vertical placement relative to trigger */
    placement?: 'above' | 'below';
    /** Trigger element(s) */
    children: Snippet;
  }

  let { text, shortcut, placement = 'above', children }: Props = $props();

  const uid = $props.id();
  let wrap: HTMLDivElement;
  let tip: HTMLDivElement;
  let timer: ReturnType<typeof setTimeout> | undefined;
  let entrance: Animation | undefined;

  function place() {
    const box = wrap.getBoundingClientRect();
    const center = box.left + box.width / 2;
    const left = Math.max(
      8,
      Math.min(innerWidth - tip.offsetWidth - 8, center - tip.offsetWidth / 2),
    );
    const above = box.top - tip.offsetHeight - 8;
    const below =
      above < 8 || (placement === 'below' && box.bottom + tip.offsetHeight + 16 <= innerHeight);
    tip.classList.toggle('below', below);
    tip.style.left = `${left}px`;
    tip.style.top = `${below ? box.bottom + 8 : above}px`;
    tip.style.setProperty('--arrow', `${center - left}px`);
  }

  function dismiss() {
    clearTimeout(timer);
    entrance?.cancel();
    if (current?.dismiss !== dismiss) return;
    current = undefined;
    warmUntil = performance.now() + 300;
    if (tip?.matches(':popover-open')) tip.hidePopover();
    document.removeEventListener('keydown', escape, true);
    window.removeEventListener('resize', place);
    window.removeEventListener('scroll', place, true);
  }

  function escape(event: KeyboardEvent) {
    if (event.key !== 'Escape') return;
    event.preventDefault();
    event.stopPropagation();
    dismiss();
  }

  function reveal() {
    if (!wrap?.isConnected || current?.tip === tip) return;
    const previous = current?.tip.getBoundingClientRect();
    current?.dismiss();
    current = { tip, dismiss };
    tip.showPopover();
    place();
    document.addEventListener('keydown', escape, true);
    window.addEventListener('resize', place);
    window.addEventListener('scroll', place, true);
    if (matchMedia('(prefers-reduced-motion: reduce)').matches) return;
    const box = tip.getBoundingClientRect();
    if (previous) {
      entrance = tip.animate(
        [
          { transform: `translate(${previous.left - box.left}px, ${previous.top - box.top}px)` },
          { transform: 'none' },
        ],
        { duration: 320, easing: getComputedStyle(tip).getPropertyValue('--cui-ease-spring').trim() },
      );
    } else {
      entrance = tip.animate(
        [
          { opacity: 0, transform: 'scale(.92)' },
          { opacity: 1, transform: 'none' },
        ],
        { duration: 160, easing: 'ease' },
      );
    }
  }

  function show(keyboard = false) {
    clearTimeout(timer);
    if (keyboard || current || performance.now() < warmUntil) reveal();
    else timer = setTimeout(reveal, 450);
  }

  function hide() {
    clearTimeout(timer);
    timer = setTimeout(dismiss, 80);
  }

  onMount(() => {
    const trigger = wrap.querySelector<HTMLElement>('button, a[href], [tabindex]');
    const describedBy = trigger?.getAttribute('aria-describedby');
    trigger?.setAttribute('aria-describedby', describedBy ? `${describedBy} ${uid}` : uid);
    const root = wrap;
    root.addEventListener('click', dismiss);
    return () => {
      root.removeEventListener('click', dismiss);
      dismiss();
    };
  });
</script>

<div
  class="tooltip-wrap"
  bind:this={wrap}
  onpointerenter={(e) => {
    if (e.pointerType === 'mouse') show();
  }}
  onpointerleave={(e) => {
    if (e.pointerType === 'mouse') hide();
  }}
  onfocusin={(e) => {
    if (e.target instanceof HTMLElement && e.target.matches(':focus-visible')) show(true);
  }}
  onfocusout={hide}
>
  {@render children()}
  <div id={uid} bind:this={tip} class="tooltip-bubble" role="tooltip" popover="manual">
    <span>{text}</span>
    {#if shortcut}<kbd>{shortcut}</kbd>{/if}
  </div>
</div>

<style>
  .tooltip-wrap {
    display: inline-flex;
    align-items: center;
    justify-content: center;
  }
  .tooltip-bubble {
    position: fixed;
    inset: auto;
    margin: 0;
    padding: 6px 11px;
    min-height: 34px;
    max-width: min(32ch, 100vw - 16px);
    overflow: visible;
    overflow-wrap: anywhere;
    pointer-events: none;
    border: 1px solid var(--cui-line-strong);
    border-radius: var(--cui-radius-tag);
    background: var(--cui-surface-3);
    color: var(--cui-text-primary);
    box-shadow: var(--cui-shadow-overlay);
    font: 600 var(--cui-text-xs)/1.35 var(--cui-font-body);
    transform-origin: var(--arrow) 100%;
  }
  .tooltip-bubble:popover-open {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .tooltip-bubble::after {
    content: '';
    position: absolute;
    width: 10px;
    height: 10px;
    left: clamp(8px, var(--arrow) - 5px, 100% - 18px);
    bottom: -5px;
    transform: rotate(45deg);
    background: inherit;
    border-right: 1px solid var(--cui-line-strong);
    border-bottom: 1px solid var(--cui-line-strong);
    border-radius: 2px;
  }
  .tooltip-bubble:global(.below) {
    transform-origin: var(--arrow) 0;
  }
  .tooltip-bubble:global(.below)::after {
    top: -5px;
    bottom: auto;
    border-right: 0;
    border-bottom: 0;
    border-left: 1px solid var(--cui-line-strong);
    border-top: 1px solid var(--cui-line-strong);
  }
  kbd {
    padding: 2px 6px;
    border-radius: var(--cui-radius-badge);
    background: var(--cui-surface-2);
    border: 1px solid var(--cui-line);
    color: var(--cui-text-secondary);
    font-family: var(--cui-font-mono);
  }
</style>
