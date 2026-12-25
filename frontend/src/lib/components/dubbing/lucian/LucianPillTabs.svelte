<!-- Lucian UX/UI Prompt #039 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#039 -->
<script lang="ts">
  import type { Snippet } from 'svelte';
  import { onMount, tick } from 'svelte';

  export interface LucianPillTabItem {
    id: string;
    label: string;
    badge?: string;
  }

  interface Props {
    tabs: LucianPillTabItem[];
    active?: string;
    ariaLabel?: string;
    onchange?: (tabId: string) => void;
    children?: Snippet;
  }

  let {
    tabs,
    active = $bindable(''),
    ariaLabel = 'Tabs',
    onchange,
    children,
  }: Props = $props();

  const uid = $props.id();
  let root: HTMLDivElement | undefined = $state();
  let barEl: HTMLDivElement | undefined = $state();
  let pillEl: HTMLSpanElement | undefined = $state();
  let tabEls: Array<HTMLButtonElement | undefined> = $state([]);

  let activeIndex = $derived.by(() => {
    const idx = tabs.findIndex((t) => t.id === active);
    return idx >= 0 ? idx : 0;
  });

  function movePill(animate = true) {
    if (!pillEl) return;
    const t = tabEls[activeIndex];
    if (!t) return;
    if (!animate) pillEl.style.transition = 'none';
    pillEl.style.setProperty('--x', `${t.offsetLeft}px`);
    pillEl.style.setProperty('--w', `${t.offsetWidth}px`);
    if (!animate) {
      void pillEl.offsetWidth;
      pillEl.style.transition = '';
    }
  }

  function select(id: string, focus = false, idx?: number) {
    if (id === active) return;
    active = id;
    onchange?.(id);
    movePill(true);
    if (focus && typeof idx === 'number') {
      tabEls[idx]?.focus();
    }
  }

  function handleKeydown(e: KeyboardEvent, i: number) {
    const d = e.key === 'ArrowRight' ? 1 : e.key === 'ArrowLeft' ? -1 : 0;
    if (!d) return;
    e.preventDefault();
    const nextIdx = (i + d + tabs.length) % tabs.length;
    select(tabs[nextIdx].id, true, nextIdx);
  }

  $effect(() => {
    void activeIndex;
    void tabs.length;
    tick().then(() => movePill(true));
  });

  onMount(() => {
    if (!active && tabs[0]) active = tabs[0].id;
    const ro = new ResizeObserver(() => movePill(false));
    if (barEl) ro.observe(barEl);
    tick().then(() => movePill(false));
    return () => ro.disconnect();
  });
</script>

<div bind:this={root} class="ux u039">
  <div bind:this={barEl} class="u039-tabs" role="tablist" aria-label={ariaLabel}>
    <span bind:this={pillEl} class="u039-pill" aria-hidden="true"></span>
    {#each tabs as tab, i (tab.id)}
      {@const selected = i === activeIndex}
      <button
        bind:this={tabEls[i]}
        class="u039-tab"
        type="button"
        role="tab"
        aria-selected={selected}
        aria-controls={children ? `${uid}-panel` : undefined}
        tabindex={selected ? 0 : -1}
        onclick={() => select(tab.id)}
        onkeydown={(e) => handleKeydown(e, i)}
      >
        {tab.label}
        {#if tab.badge}
          <span class="u039-badge">{tab.badge}</span>
        {/if}
      </button>
    {/each}
  </div>
  {#if children}
    <div id="{uid}-panel" class="u039-panel" role="tabpanel">
      {@render children()}
    </div>
  {/if}
</div>

<style>
  :global(.u039) {
    position: relative;
    width: 100%;
    max-width: 100%;
  }
  :global(.u039-tabs) {
    position: relative;
    display: flex;
    padding: 4px;
    border-radius: 999px;
    background: var(--ux-surface-2);
    box-shadow: 0 0 0 1px var(--ux-line);
    overflow-x: auto;
    scrollbar-width: none;
  }
  :global(.u039-tabs::-webkit-scrollbar) {
    display: none;
  }
  :global(.u039-pill) {
    position: absolute;
    left: 0;
    top: 4px;
    bottom: 4px;
    width: var(--w, 80px);
    border-radius: 999px;
    background: var(--ux-ink);
    transform: translateX(var(--x, 4px));
    box-shadow: 0 8px 16px -10px var(--ux-shadow-strong);
    transition:
      transform 0.5s var(--ux-spring),
      width 0.5s var(--ux-spring);
  }
  :global(.u039-tab) {
    position: relative;
    z-index: 1;
    flex: 1;
    min-width: fit-content;
    height: 38px;
    border: 0;
    padding: 0 14px;
    border-radius: 999px;
    background: none;
    font-size: 13.5px;
    font-weight: 680;
    color: var(--ux-ink-2);
    white-space: nowrap;
    transition: color 0.35s var(--ux-ease);
  }
  :global(.u039-tab[aria-selected='true']) {
    color: var(--ux-page);
  }
  :global(.u039-tab:focus-visible) {
    outline: 2px solid var(--ux-accent);
    outline-offset: 2px;
  }
  :global(.u039-panel) {
    position: relative;
    margin-top: 12px;
  }
  :global(.u039-badge) {
    margin-left: 6px;
    padding: 2px 6px;
    border-radius: 6px;
    font-size: 10.5px;
    font-weight: 800;
    background: var(--ux-accent-soft);
    color: var(--ux-accent);
    vertical-align: 1px;
  }
</style>
