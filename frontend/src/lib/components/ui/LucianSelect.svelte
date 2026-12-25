<!-- Lucian UX/UI Prompt #031 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#031 -->
<script lang="ts">
  import { onDestroy } from 'svelte';

  export interface LucianSelectOption {
    value: string;
    label: string;
    sub?: string;
  }

  interface Props {
    value: string;
    options: LucianSelectOption[];
    ariaLabel: string;
    id?: string;
    disabled?: boolean;
    compact?: boolean;
    preferUp?: boolean;
    onchange?: (value: string) => void;
  }

  let {
    value = $bindable(''),
    options,
    ariaLabel,
    id,
    disabled = false,
    compact = false,
    preferUp = false,
    onchange,
  }: Props = $props();

  const uid = $props.id();
  const listId = `${uid}-list`;

  let rootEl = $state<HTMLDivElement | null>(null);
  let btnEl = $state<HTMLButtonElement | null>(null);
  let listEl = $state<HTMLUListElement | null>(null);
  let valueEl = $state<HTMLSpanElement | null>(null);

  let open = $state(false);
  let openUp = $state(false);
  let activeIndex = $state(0);
  let typed = '';
  let typeTimer: ReturnType<typeof setTimeout> | null = null;
  let blurTimer: ReturnType<typeof setTimeout> | null = null;

  const selectedIndex = $derived.by(() => {
    const idx = options.findIndex((o) => o.value === value);
    return idx >= 0 ? idx : 0;
  });

  const selected = $derived(options[selectedIndex] ?? options[0] ?? { value: '', label: '' });

  function isReducedMotion(): boolean {
    if (typeof window === 'undefined') return false;
    return window.matchMedia('(prefers-reduced-motion: reduce)').matches;
  }

  function scrollActiveIntoView(idx: number) {
    const optEl = listEl?.querySelector<HTMLElement>(`#${CSS.escape(`${uid}-${idx}`)}`);
    optEl?.scrollIntoView({ block: 'nearest' });
  }

  function findScrollBounds(el: HTMLElement): { top: number; bottom: number } {
    let top = 0;
    let bottom = window.innerHeight;
    let cur = el.parentElement;
    while (cur && cur !== document.body) {
      const style = getComputedStyle(cur);
      if (/(auto|scroll|clip|hidden)/.test(style.overflowY)) {
        const r = cur.getBoundingClientRect();
        top = Math.max(top, r.top);
        bottom = Math.min(bottom, r.bottom);
      }
      cur = cur.parentElement;
    }
    return { top, bottom };
  }

  function computePlacement() {
    if (!btnEl || typeof window === 'undefined') {
      openUp = preferUp;
      return;
    }
    const rect = btnEl.getBoundingClientRect();
    const bounds = findScrollBounds(btnEl);
    const estHeight = Math.min(264, options.length * (compact ? 34 : 42) + 16);
    const spaceBelow = bounds.bottom - rect.bottom - 12;
    const spaceAbove = rect.top - bounds.top - 12;
    if (preferUp) {
      openUp = spaceAbove >= estHeight || spaceAbove >= spaceBelow;
      return;
    }
    openUp = spaceBelow < estHeight && spaceAbove > spaceBelow;
  }

  function openList() {
    if (disabled || options.length === 0) return;
    computePlacement();
    open = true;
    activeIndex = selectedIndex;
    queueMicrotask(() => {
      listEl?.focus({ preventScroll: true });
      scrollActiveIntoView(selectedIndex);
    });
  }

  function closeList(refocus: boolean) {
    if (!open) return;
    open = false;
    if (refocus) {
      btnEl?.focus({ preventScroll: true });
    }
  }

  function choose(index: number) {
    const opt = options[index];
    if (!opt) return;
    const changed = opt.value !== value;
    value = opt.value;
    if (changed) {
      onchange?.(opt.value);
    }
    if (valueEl && typeof valueEl.animate === 'function' && !isReducedMotion()) {
      valueEl.animate(
        [
          { transform: 'translateY(8px)', opacity: 0 },
          { transform: 'none', opacity: 1 },
        ],
        { duration: 380, easing: 'cubic-bezier(.34,1.45,.64,1)' },
      );
    }
    closeList(true);
  }

  function handleTriggerKeydown(e: KeyboardEvent) {
    if (disabled) return;
    if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
      e.preventDefault();
      openList();
    }
  }

  function handleListKeydown(e: KeyboardEvent) {
    if (e.key === 'ArrowDown') {
      e.preventDefault();
      activeIndex = Math.min(options.length - 1, activeIndex + 1);
      scrollActiveIntoView(activeIndex);
    } else if (e.key === 'ArrowUp') {
      e.preventDefault();
      activeIndex = Math.max(0, activeIndex - 1);
      scrollActiveIntoView(activeIndex);
    } else if (e.key === 'Home') {
      e.preventDefault();
      activeIndex = 0;
      scrollActiveIntoView(activeIndex);
    } else if (e.key === 'End') {
      e.preventDefault();
      activeIndex = Math.max(0, options.length - 1);
      scrollActiveIntoView(activeIndex);
    } else if (e.key === 'Enter' || e.key === ' ') {
      e.preventDefault();
      choose(activeIndex);
    } else if (e.key === 'Escape') {
      e.preventDefault();
      closeList(true);
    } else if (e.key === 'Tab') {
      closeList(false);
    } else if (e.key.length === 1 && !e.ctrlKey && !e.metaKey && !e.altKey) {
      typed += e.key.toLowerCase();
      if (typeTimer) clearTimeout(typeTimer);
      typeTimer = setTimeout(() => {
        typed = '';
        typeTimer = null;
      }, 600);
      const hit = options.findIndex(
        (o) => o.label.toLowerCase().startsWith(typed) || o.value.toLowerCase().startsWith(typed),
      );
      if (hit >= 0) {
        activeIndex = hit;
        scrollActiveIntoView(activeIndex);
      }
    }
  }

  function handleListBlur() {
    if (blurTimer) clearTimeout(blurTimer);
    blurTimer = setTimeout(() => {
      blurTimer = null;
      if (rootEl && !rootEl.contains(document.activeElement)) {
        closeList(false);
      }
    }, 0);
  }

  $effect(() => {
    if (!open || typeof document === 'undefined') return;
    const onPointerDown = (e: PointerEvent) => {
      if (rootEl && !rootEl.contains(e.target as Node)) {
        closeList(false);
      }
    };
    document.addEventListener('pointerdown', onPointerDown);
    return () => {
      document.removeEventListener('pointerdown', onPointerDown);
    };
  });

  onDestroy(() => {
    if (typeTimer) clearTimeout(typeTimer);
    if (blurTimer) clearTimeout(blurTimer);
  });
</script>

<div
  class="ux u031-wrap"
  class:is-open={open}
  class:is-up={openUp}
  class:is-compact={compact}
  bind:this={rootEl}
>
  <button
    {id}
    bind:this={btnEl}
    class="u031-btn"
    type="button"
    {disabled}
    aria-haspopup="listbox"
    aria-expanded={open}
    aria-controls={listId}
    aria-label={ariaLabel}
    onclick={() => (open ? closeList(true) : openList())}
    onkeydown={handleTriggerKeydown}
  >
    <span class="u031-v" bind:this={valueEl}>
      <b>{selected.label}</b>
      {#if selected.sub}
        <small>{selected.sub}</small>
      {/if}
    </span>
    <svg class="u031-car" viewBox="0 0 18 18" aria-hidden="true">
      <path d="M4.5 7l4.5 4.5L13.5 7" />
    </svg>
  </button>

  <ul
    bind:this={listEl}
    id={listId}
    class="u031-list"
    class:is-open={open}
    role="listbox"
    tabindex="-1"
    aria-label={ariaLabel}
    aria-activedescendant={open && options[activeIndex] ? `${uid}-${activeIndex}` : undefined}
    onkeydown={handleListKeydown}
    onblur={handleListBlur}
  >
    <li class="u031-hl" role="presentation" aria-hidden="true" style="--i:{activeIndex}"></li>
    {#each options as opt, i (opt.value)}
      <!-- Keyboard selection is managed on the parent listbox via aria-activedescendant. -->
      <!-- svelte-ignore a11y_click_events_have_key_events -->
      <li
        id={`${uid}-${i}`}
        class="u031-o"
        role="option"
        aria-selected={opt.value === value}
        onpointermove={() => {
          if (activeIndex !== i) activeIndex = i;
        }}
        onclick={() => choose(i)}
      >
        <span class="u031-o-copy">
          <span class="u031-o-label">{opt.label}</span>
          {#if opt.sub}
            <small>{opt.sub}</small>
          {/if}
        </span>
        <svg class="u031-ck" viewBox="0 0 18 18" aria-hidden="true">
          <path d="M4 9.5l3.5 3.5L14 6" />
        </svg>
      </li>
    {/each}
  </ul>
</div>

<style>
  .u031-wrap {
    --u031-row-h: 42px;
    position: relative;
    width: 100%;
    min-width: 0;
  }

  .u031-wrap.is-compact {
    --u031-row-h: 34px;
  }

  .u031-wrap.is-compact .u031-list {
    scrollbar-gutter: auto;
  }

  .u031-wrap.is-compact .u031-btn {
    min-height: 32px;
    padding: 4px 10px;
    gap: 6px;
    clip-path: var(--cui-chamfer-xs);
    background:
      linear-gradient(135deg, var(--u031-edge) 0 4px, transparent 4.3px),
      linear-gradient(315deg, var(--u031-edge) 0 4px, transparent 4.3px),
      var(--cui-surface-2);
    background-origin: border-box;
  }

  .u031-wrap.is-compact .u031-v b {
    font-size: var(--cui-text-xs);
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
  }

  .u031-wrap.is-open {
    z-index: var(--cui-z-dropdown, 100);
  }

  .u031-btn {
    --u031-edge: var(--cui-line);
    display: flex;
    align-items: center;
    gap: 10px;
    width: 100%;
    min-height: 44px;
    padding: 6px 12px;
    border: 1px solid var(--u031-edge);
    border-radius: 0;
    clip-path: var(--cui-chamfer-sm);
    background:
      linear-gradient(135deg, var(--u031-edge) 0 5.5px, transparent 5.8px),
      linear-gradient(315deg, var(--u031-edge) 0 5.5px, transparent 5.8px),
      var(--cui-surface-2);
    background-origin: border-box;
    color: var(--cui-text-primary);
    text-align: left;
    cursor: pointer;
    transition:
      box-shadow 0.25s var(--ux-ease),
      border-color 0.25s var(--ux-ease),
      background-color 0.25s var(--ux-ease);
  }

  .u031-btn:hover:not(:disabled) {
    --u031-edge: var(--cui-line-strong);
    background:
      linear-gradient(135deg, var(--u031-edge) 0 5.5px, transparent 5.8px),
      linear-gradient(315deg, var(--u031-edge) 0 5.5px, transparent 5.8px),
      color-mix(in srgb, var(--cui-surface-2) 86%, var(--cui-text-primary) 4%);
    background-origin: border-box;
  }

  .u031-btn:disabled {
    opacity: 0.55;
    cursor: not-allowed;
  }

  .u031-btn:focus-visible,
  .u031-wrap.is-open .u031-btn[aria-expanded='true'] {
    --u031-edge: var(--cui-primary);
    outline: 0;
    background:
      linear-gradient(135deg, var(--u031-edge) 0 5.5px, transparent 5.8px),
      linear-gradient(315deg, var(--u031-edge) 0 5.5px, transparent 5.8px),
      var(--cui-surface-1);
    background-origin: border-box;
    filter: drop-shadow(0 0 8px color-mix(in srgb, var(--cui-primary) 26%, transparent));
  }

  .u031-v {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .u031-v b {
    display: block;
    font-size: var(--cui-text-sm);
    font-weight: 600;
    line-height: 1.25;
    color: var(--cui-text-primary);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .u031-v small {
    display: block;
    font-size: 0.6875rem;
    line-height: 1.25;
    color: var(--cui-text-tertiary);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .u031-car {
    width: 16px;
    height: 16px;
    flex: none;
    fill: none;
    stroke: var(--cui-text-tertiary);
    stroke-width: 2.2;
    stroke-linecap: round;
    stroke-linejoin: round;
    transition:
      transform 0.45s var(--ux-spring),
      stroke 0.2s var(--ux-ease);
  }

  .u031-btn[aria-expanded='true'] .u031-car {
    transform: rotate(180deg);
    stroke: var(--cui-primary);
  }

  .u031-list {
    position: absolute;
    z-index: var(--cui-z-dropdown, 100);
    left: 0;
    right: 0;
    top: calc(100% + 6px);
    max-height: min(264px, 42dvh);
    overflow-y: auto;
    overflow-x: hidden;
    overscroll-behavior: contain;
    scrollbar-gutter: stable;
    margin: 0;
    padding: 6px;
    list-style: none;
    border-radius: var(--cui-radius-card);
    background: var(--cui-surface-1);
    box-shadow:
      0 0 0 1px color-mix(in srgb, var(--cui-primary) 26%, var(--cui-line-strong)),
      var(--cui-shadow-overlay);
    transform-origin: 50% 0;
    outline: none;
    opacity: 0;
    transform: translateY(-6px) scaleY(0.92);
    visibility: hidden;
    pointer-events: none;
    transition:
      opacity 0.2s var(--ux-ease),
      transform 0.4s var(--ux-spring),
      visibility 0s 0.4s;
  }

  .u031-wrap.is-up .u031-list {
    top: auto;
    bottom: calc(100% + 6px);
    transform-origin: 50% 100%;
    transform: translateY(6px) scaleY(0.92);
  }

  .u031-list.is-open {
    opacity: 1;
    transform: none;
    visibility: visible;
    pointer-events: auto;
    transition:
      opacity 0.2s var(--ux-ease),
      transform 0.45s var(--ux-spring);
  }

  .u031-hl {
    position: absolute;
    left: 6px;
    right: 6px;
    top: 6px;
    height: var(--u031-row-h);
    border-radius: 0;
    clip-path: var(--cui-chamfer-xs);
    background: color-mix(in srgb, var(--cui-primary) 13%, var(--cui-surface-2));
    transform: translateY(calc(var(--i, 0) * var(--u031-row-h)));
    transition: transform 0.35s var(--ux-spring);
    pointer-events: none;
  }

  .u031-o {
    position: relative;
    display: flex;
    align-items: center;
    gap: 10px;
    height: var(--u031-row-h);
    padding: 0 10px;
    border-radius: 0;
    clip-path: var(--cui-chamfer-xs);
    cursor: pointer;
    color: var(--cui-text-primary);
  }

  .u031-o-copy {
    min-width: 0;
    flex: 1;
    display: flex;
    align-items: baseline;
    gap: 6px;
    overflow: hidden;
  }

  .u031-o-label {
    font-size: var(--cui-text-xs);
    font-weight: 600;
    white-space: nowrap;
  }

  .u031-o small {
    font-size: 0.6875rem;
    font-weight: 500;
    color: var(--cui-text-tertiary);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .u031-ck {
    margin-inline-start: auto;
    width: 16px;
    height: 16px;
    flex: none;
    fill: none;
    stroke: var(--cui-primary);
    stroke-width: 2.6;
    stroke-linecap: round;
    stroke-linejoin: round;
    opacity: 0;
    transform: scale(0.4);
    transition:
      opacity 0.2s var(--ux-ease),
      transform 0.4s var(--ux-spring);
  }

  .u031-o[aria-selected='true'] .u031-ck {
    opacity: 1;
    transform: none;
  }

  @media (forced-colors: active) {
    .u031-btn:focus-visible,
    .u031-wrap.is-open .u031-btn[aria-expanded='true'] {
      outline: 2px solid Highlight;
      outline-offset: 2px;
    }
    .u031-list {
      border: 1px solid CanvasText;
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .u031-btn,
    .u031-car,
    .u031-list,
    .u031-list.is-open,
    .u031-hl,
    .u031-ck {
      transition-duration: 0.001ms;
    }
  }
</style>
