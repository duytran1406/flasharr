<!-- Lucian UX/UI Prompt #273 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#273 -->
<script lang="ts">
  import type { Snippet } from 'svelte';
  import { onMount } from 'svelte';

  export interface LucianDetailItem {
    id: string;
    title: string;
    subtitle?: string;
    badge?: string;
    avatarText?: string;
    avatarColor?: string;
  }

  interface Props {
    title?: string;
    items: LucianDetailItem[];
    selectedId?: string | null;
    open?: boolean;
    onselect?: (item: LucianDetailItem, index: number) => void;
    onclose?: () => void;
    detail?: Snippet<[LucianDetailItem, number]>;
  }

  let {
    title = '',
    items,
    selectedId = $bindable<string | null>(null),
    open = $bindable(false),
    onselect,
    onclose,
    detail,
  }: Props = $props();

  let root: HTMLDivElement | undefined = $state();
  let curIdx = $derived.by(() => {
    if (!selectedId) return -1;
    return items.findIndex((it) => it.id === selectedId);
  });
  let currentItem = $derived(curIdx >= 0 ? items[curIdx] : null);

  function selectIndex(i: number) {
    if (i < 0 || i >= items.length) return;
    selectedId = items[i].id;
    open = true;
    onselect?.(items[i], i);
  }

  function closePanel() {
    open = false;
    onclose?.();
  }

  function handleKeydown(e: KeyboardEvent) {
    if (!open) return;
    const tag = (e.target as HTMLElement | null)?.tagName?.toLowerCase();
    if (tag === 'input' || tag === 'textarea') return;
    if (e.key === 'Escape') {
      e.preventDefault();
      closePanel();
    } else if (e.key === 'j' || e.key === 'J' || e.key === 'ArrowDown') {
      if (curIdx < items.length - 1) {
        e.preventDefault();
        selectIndex(curIdx + 1);
      }
    } else if (e.key === 'k' || e.key === 'K' || e.key === 'ArrowUp') {
      if (curIdx > 0) {
        e.preventDefault();
        selectIndex(curIdx - 1);
      }
    }
  }

  onMount(() => {
    return () => {};
  });
</script>

<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<div
  bind:this={root}
  class="ux u273"
  class:is-open={open}
  role="region"
  aria-label={title || 'Detail list'}
  onkeydown={handleKeydown}
>
  {#if title}
    <div class="u273-hd">{title}</div>
  {/if}
  <ul class="u273-ls">
    {#each items as item, i (item.id)}
      {@const isOn = i === curIdx}
      <li>
        <button
          type="button"
          class="u273-rw"
          class:is-on={isOn}
          aria-current={isOn ? 'true' : undefined}
          onclick={() => selectIndex(i)}
        >
          {#if item.avatarText}
            <span
              class="u273-av"
              style:background={item.avatarColor ?? 'var(--ux-accent)'}
            >
              {item.avatarText}
            </span>
          {/if}
          <div>
            <b>{item.title}</b>
            {#if item.subtitle}<small>{item.subtitle}</small>{/if}
          </div>
          {#if item.badge}<em>{item.badge}</em>{/if}
        </button>
      </li>
    {/each}
  </ul>

  {#if open && currentItem}
    <!-- svelte-ignore a11y_click_events_have_key_events -->
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div class="u273-ov" aria-hidden="true" onclick={closePanel}></div>
    <aside class="u273-pn" aria-label={currentItem.title}>
      <div class="u273-tb">
        <button
          type="button"
          class="u273-pv"
          aria-label="Previous item"
          disabled={curIdx <= 0}
          onclick={() => selectIndex(curIdx - 1)}
        >
          <svg viewBox="0 0 11 11" aria-hidden="true">
            <path d="M2 7l3.5-3.5L9 7" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" />
          </svg>
        </button>
        <button
          type="button"
          class="u273-nx"
          aria-label="Next item"
          disabled={curIdx >= items.length - 1}
          onclick={() => selectIndex(curIdx + 1)}
        >
          <svg viewBox="0 0 11 11" aria-hidden="true">
            <path d="M2 4l3.5 3.5L9 4" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" />
          </svg>
        </button>
        <span class="u273-ix">{curIdx + 1} / {items.length}</span>
        <button
          type="button"
          class="u273-x"
          aria-label="Close panel"
          onclick={closePanel}
        >
          <svg viewBox="0 0 11 11" aria-hidden="true">
            <path d="M2.5 2.5l6 6M8.5 2.5l-6 6" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" />
          </svg>
        </button>
      </div>
      <div class="u273-bd" aria-live="polite">
        {#if detail}
          {@render detail(currentItem, curIdx)}
        {:else}
          <div class="u273-pg">
            <h4>{currentItem.title}</h4>
            {#if currentItem.subtitle}<small>{currentItem.subtitle}</small>{/if}
          </div>
        {/if}
      </div>
    </aside>
  {/if}
</div>

<style>
  :global(.u273) {
    position: relative;
    width: 100%;
    max-width: 100%;
    min-height: 220px;
    border-radius: 20px;
    overflow: hidden;
    background: var(--ux-surface);
    box-shadow:
      0 0 0 1px var(--ux-line),
      0 20px 44px -28px var(--ux-shadow-strong);
    color: var(--ux-ink);
  }
  :global(.u273-hd) {
    padding: 14px 16px 8px;
    font-size: 14.5px;
    font-weight: 850;
    letter-spacing: -0.025em;
  }
  :global(.u273-ls) {
    margin: 0;
    padding: 0 8px 10px;
    list-style: none;
  }
  :global(.u273-rw) {
    display: flex;
    align-items: center;
    gap: 10px;
    width: 100%;
    min-height: 48px;
    padding: 6px 10px;
    border: 0;
    border-radius: 12px;
    background: none;
    color: var(--ux-ink);
    font: inherit;
    text-align: left;
    cursor: pointer;
    transition:
      background 0.2s,
      box-shadow 0.2s;
  }
  :global(.u273-rw:hover) {
    background: var(--ux-surface-2);
  }
  :global(.u273-rw.is-on) {
    background: color-mix(in srgb, var(--ux-accent) 12%, transparent);
    box-shadow: inset 3px 0 0 var(--ux-accent);
  }
  :global(.u273-rw:focus-visible) {
    outline: 2px solid var(--ux-accent);
    outline-offset: -2px;
  }
  :global(.u273-av) {
    flex: none;
    width: 30px;
    height: 30px;
    border-radius: 50%;
    display: grid;
    place-items: center;
    color: var(--ux-accent-ink);
    font-size: 11px;
    font-weight: 850;
  }
  :global(.u273-rw div) {
    flex: 1;
    min-width: 0;
  }
  :global(.u273-rw b) {
    display: block;
    font-size: 12.5px;
    font-weight: 760;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  :global(.u273-rw small) {
    display: block;
    font-size: 11px;
    font-weight: 600;
    color: var(--ux-ink-3);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  :global(.u273-rw em) {
    flex: none;
    padding: 2px 8px;
    border-radius: 999px;
    background: var(--ux-surface-2);
    font-style: normal;
    font-size: 10px;
    font-weight: 780;
    color: var(--ux-ink-2);
  }
  :global(.u273-ov) {
    position: absolute;
    inset: 0;
    background: rgba(0, 0, 0, 0.35);
    z-index: 4;
  }
  :global(.u273-pn) {
    position: absolute;
    top: 8px;
    right: 8px;
    bottom: 8px;
    width: min(320px, calc(100% - 16px));
    display: flex;
    flex-direction: column;
    border-radius: 16px;
    background: var(--ux-surface-2);
    box-shadow:
      0 0 0 1px var(--ux-line-2),
      -12px 0 36px -14px var(--ux-shadow-strong);
    z-index: 5;
    overflow: hidden;
    animation: u273-slide 0.35s cubic-bezier(0.3, 1.1, 0.4, 1);
  }
  @keyframes u273-slide {
    from {
      transform: translateX(24px);
      opacity: 0;
    }
  }
  :global(.u273-tb) {
    display: flex;
    align-items: center;
    gap: 4px;
    padding: 10px 10px 6px;
    border-bottom: 1px solid var(--ux-line);
  }
  :global(.u273-tb button) {
    width: 28px;
    height: 28px;
    border: 0;
    border-radius: 8px;
    background: var(--ux-surface-3);
    color: var(--ux-ink-2);
    display: grid;
    place-items: center;
    cursor: pointer;
  }
  :global(.u273-tb button:disabled) {
    opacity: 0.35;
    cursor: default;
  }
  :global(.u273-tb svg) {
    width: 11px;
    height: 11px;
  }
  :global(.u273-tb span) {
    margin-right: auto;
    margin-left: 6px;
    font-size: 11px;
    font-weight: 760;
    color: var(--ux-ink-3);
    font-variant-numeric: tabular-nums;
  }
  :global(.u273-bd) {
    position: relative;
    flex: 1;
    overflow-y: auto;
    padding: 12px 14px;
  }
  :global(.u273-pg h4) {
    margin: 0;
    font-size: 14.5px;
    font-weight: 800;
  }
  :global(.u273-pg small) {
    display: block;
    margin-top: 4px;
    font-size: 12px;
    color: var(--ux-ink-3);
  }
  :global(.u273 button:focus-visible) {
    outline: 2px solid var(--ux-accent);
    outline-offset: 2px;
  }
  @media (prefers-reduced-motion: reduce) {
    :global(.u273-pn) {
      animation: none;
    }
  }
</style>
