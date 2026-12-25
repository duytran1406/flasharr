<!-- Lucian UX/UI Prompt #023 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#023 -->
<script lang="ts">
  import type { Snippet } from 'svelte';
  import { onMount } from 'svelte';

  export interface LucianExpandSettingSubOption {
    value: string;
    label: string;
  }

  export interface LucianExpandSettingItem {
    id: string;
    title: string;
    subtitle?: string;
    iconGradient?: string;
    iconPath?: string;
    checked: boolean;
    disabled?: boolean;
    subOptions?: LucianExpandSettingSubOption[];
    subValue?: string;
    subAriaLabel?: string;
  }

  interface Props {
    title?: string;
    items: LucianExpandSettingItem[];
    badgeLabel?: string;
    turnAllOffLabel?: string;
    hideFooterButton?: boolean;
    ontoggle?: (id: string, checked: boolean) => void;
    onsubchange?: (id: string, value: string) => void;
    onturnalloff?: () => void;
    extra?: Snippet<[LucianExpandSettingItem]>;
  }

  let {
    title = 'Settings',
    items = $bindable([]),
    badgeLabel,
    turnAllOffLabel = 'Turn all off',
    hideFooterButton = false,
    ontoggle,
    onsubchange,
    onturnalloff,
    extra,
  }: Props = $props();

  let root: HTMLDivElement | undefined = $state();
  let timers: Array<ReturnType<typeof setTimeout>> = [];
  let rm = $state(false);
  let onCount = $derived(items.filter((it) => it.checked).length);
  let badgeText = $derived(badgeLabel ?? (onCount > 0 ? `${onCount} on` : 'All off'));

  function toggleItem(item: LucianExpandSettingItem) {
    if (item.disabled) return;
    const next = !item.checked;
    item.checked = next;
    ontoggle?.(item.id, next);
  }

  function pickSub(item: LucianExpandSettingItem, val: string) {
    item.subValue = val;
    onsubchange?.(item.id, val);
  }

  function handleSubKey(
    e: KeyboardEvent,
    item: LucianExpandSettingItem,
    subIdx: number,
    container: HTMLElement | null
  ) {
    const opts = item.subOptions;
    if (!opts?.length) return;
    const d = e.key === 'ArrowRight' ? 1 : e.key === 'ArrowLeft' ? -1 : 0;
    if (!d) return;
    e.preventDefault();
    const nextIdx = (subIdx + d + opts.length) % opts.length;
    pickSub(item, opts[nextIdx].value);
    const btns = container?.querySelectorAll<HTMLButtonElement>('.u023-opt');
    btns?.[nextIdx]?.focus();
  }

  function turnAllOff() {
    if (onturnalloff) {
      onturnalloff();
      return;
    }
    items.forEach((item, i) => {
      if (item.disabled || !item.checked) return;
      const t = setTimeout(
        () => {
          item.checked = false;
          ontoggle?.(item.id, false);
        },
        rm ? 0 : i * 100
      );
      timers.push(t);
    });
  }

  onMount(() => {
    const mq = window.matchMedia('(prefers-reduced-motion: reduce)');
    rm = mq.matches;
    const onChange = (e: MediaQueryListEvent) => {
      rm = e.matches;
    };
    mq.addEventListener('change', onChange);
    return () => {
      mq.removeEventListener('change', onChange);
      timers.forEach(clearTimeout);
      timers = [];
    };
  });
</script>

<div bind:this={root} class="ux u023">
  <div class="u023-top">
    <b>{title}</b>
    <span class="u023-badge" aria-live="polite">{badgeText}</span>
  </div>

  {#each items as item (item.id)}
    {@const activeSubIdx = item.subOptions
      ? Math.max(
          0,
          item.subOptions.findIndex((s) => s.value === item.subValue)
        )
      : 0}
    <div class="u023-item" class:is-off={!item.checked}>
      <div class="u023-head">
        {#if item.iconPath}
          <span
            class="u023-ic"
            style:--g={item.iconGradient ?? 'linear-gradient(140deg, var(--ux-accent), var(--ux-accent-2))'}
            aria-hidden="true"
          >
            <svg viewBox="0 0 24 24"><path d={item.iconPath} /></svg>
          </span>
        {/if}
        <div class="u023-t">
          <b>{item.title}</b>
          {#if item.subtitle}<small>{item.subtitle}</small>{/if}
        </div>
        <button
          class="u023-sw"
          type="button"
          role="switch"
          aria-checked={item.checked}
          aria-label={item.title}
          disabled={item.disabled}
          onclick={() => toggleItem(item)}
        ></button>
      </div>

      {#if (item.subOptions && item.subOptions.length > 0) || extra}
        <div class="u023-more" class:is-open={item.checked}>
          <div>
            {#if item.subOptions && item.subOptions.length > 0}
              <div
                class="u023-opts"
                role="radiogroup"
                aria-label={item.subAriaLabel ?? item.title}
                style:--n={item.subOptions.length}
                style:--i={activeSubIdx}
              >
                <span class="u023-pill" aria-hidden="true"></span>
                {#each item.subOptions as sub, sIdx (sub.value)}
                  {@const subChecked = sIdx === activeSubIdx}
                  <button
                    class="u023-opt"
                    type="button"
                    role="radio"
                    aria-checked={subChecked}
                    tabindex={item.checked && subChecked ? 0 : -1}
                    onclick={() => pickSub(item, sub.value)}
                    onkeydown={(e) =>
                      handleSubKey(
                        e,
                        item,
                        sIdx,
                        (e.currentTarget as HTMLElement).parentElement
                      )}
                  >
                    {sub.label}
                  </button>
                {/each}
              </div>
            {/if}
            {#if extra}
              <div class="u023-extra">
                {@render extra(item)}
              </div>
            {/if}
          </div>
        </div>
      {/if}
    </div>
  {/each}

  {#if !hideFooterButton}
    <button class="u023-all" type="button" onclick={turnAllOff}>
      {turnAllOffLabel}
    </button>
  {/if}
</div>

<style>
  :global(.u023) {
    position: relative;
    display: flex;
    flex-direction: column;
    width: 100%;
    max-width: 100%;
    padding: 16px 16px 14px;
    border-radius: 20px;
    background: var(--ux-surface);
    box-shadow:
      0 0 0 1px var(--ux-line),
      0 20px 40px -28px var(--ux-shadow-strong);
  }
  :global(.u023-top) {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 0 2px 10px;
  }
  :global(.u023-top b) {
    font-size: 16px;
    font-weight: 760;
    letter-spacing: -0.025em;
  }
  :global(.u023-badge) {
    font-size: 11.5px;
    font-weight: 700;
    padding: 4px 10px;
    border-radius: 999px;
    background: var(--ux-accent-soft);
    color: var(--ux-accent);
    font-variant-numeric: tabular-nums;
    transition:
      background-color 0.3s,
      color 0.3s;
  }
  :global(.u023-item) {
    border-top: 1px solid var(--ux-line);
  }
  :global(.u023-head) {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 12px 2px;
  }
  :global(.u023-ic) {
    width: 36px;
    height: 36px;
    flex: none;
    border-radius: 11px;
    display: grid;
    place-items: center;
    color: var(--ux-accent-ink);
    background: var(--g);
    transition:
      filter 0.5s var(--ux-ease),
      opacity 0.5s var(--ux-ease);
  }
  :global(.u023-ic svg) {
    width: 18px;
    height: 18px;
    fill: none;
    stroke: currentColor;
    stroke-width: 2;
    stroke-linecap: round;
    stroke-linejoin: round;
  }
  :global(.u023-item.is-off .u023-ic) {
    filter: grayscale(1);
    opacity: 0.45;
  }
  :global(.u023-t) {
    flex: 1;
    min-width: 0;
  }
  :global(.u023-t b) {
    display: block;
    font-size: 14px;
    font-weight: 680;
    letter-spacing: -0.015em;
  }
  :global(.u023-t small) {
    display: block;
    margin-top: 2px;
    font-size: 12px;
    color: var(--ux-ink-3);
  }
  :global(.u023-sw) {
    position: relative;
    width: 48px;
    height: 28px;
    flex: none;
    border: 0;
    padding: 0;
    border-radius: 999px;
    background: var(--ux-surface-3);
    transition: background-color 0.4s var(--ux-ease);
  }
  :global(.u023-sw:disabled) {
    opacity: 0.45;
    cursor: not-allowed;
  }
  :global(.u023-sw::after) {
    content: '';
    position: absolute;
    left: 3px;
    top: 3px;
    width: 22px;
    height: 22px;
    border-radius: 50%;
    background: var(--ux-surface);
    box-shadow: 0 2px 6px -1px rgba(0, 0, 0, 0.35);
    transition:
      transform 0.5s var(--ux-spring),
      width 0.25s var(--ux-ease);
  }
  :global(.u023-sw:active:not(:disabled)::after) {
    width: 28px;
  }
  :global(.u023-sw[aria-checked='true']) {
    background: var(--ux-mint);
  }
  :global(.u023-sw[aria-checked='true']::after) {
    transform: translateX(20px);
  }
  :global(.u023-sw[aria-checked='true']:active:not(:disabled)::after) {
    transform: translateX(14px);
  }
  :global(.u023-sw:focus-visible) {
    outline: 2px solid var(--ux-accent);
    outline-offset: 3px;
  }
  :global(.u023-more) {
    display: grid;
    grid-template-rows: 0fr;
    transition: grid-template-rows 0.55s var(--ux-ease);
  }
  :global(.u023-more.is-open) {
    grid-template-rows: 1fr;
  }
  :global(.u023-more > div) {
    overflow: hidden;
    min-height: 0;
  }
  :global(.u023-opts) {
    position: relative;
    display: flex;
    margin: 0 2px 12px 48px;
    padding: 4px;
    border-radius: 12px;
    background: var(--ux-surface-2);
    opacity: 0;
    transform: translateY(-8px);
    transition:
      opacity 0.3s var(--ux-ease),
      transform 0.5s var(--ux-spring);
  }
  @media (max-width: 480px) {
    :global(.u023-opts) {
      margin-left: 2px;
    }
  }
  :global(.u023-more.is-open .u023-opts) {
    opacity: 1;
    transform: none;
    transition-delay: 0.12s;
  }
  :global(.u023-pill) {
    position: absolute;
    left: 4px;
    top: 4px;
    bottom: 4px;
    width: calc((100% - 8px) / var(--n, 3));
    border-radius: 9px;
    background: var(--ux-surface);
    box-shadow:
      0 1px 0 var(--ux-line),
      0 4px 10px -6px var(--ux-shadow-strong);
    transform: translateX(calc(var(--i, 0) * 100%));
    transition: transform 0.5s var(--ux-spring);
  }
  :global(.u023-opt) {
    position: relative;
    z-index: 1;
    flex: 1;
    height: 32px;
    border: 0;
    background: none;
    border-radius: 9px;
    font-size: 12.5px;
    font-weight: 650;
    color: var(--ux-ink-3);
    transition: color 0.3s var(--ux-ease);
  }
  :global(.u023-opt[aria-checked='true']) {
    color: var(--ux-ink);
  }
  :global(.u023-opt:focus-visible) {
    outline: 2px solid var(--ux-accent);
    outline-offset: 1px;
  }
  :global(.u023-extra) {
    padding: 0 2px 12px 48px;
  }
  @media (max-width: 480px) {
    :global(.u023-extra) {
      padding-left: 2px;
    }
  }
  :global(.u023-all) {
    margin-top: 8px;
    height: 42px;
    border: 0;
    border-radius: 13px;
    background: var(--ux-surface-2);
    font-size: 13.5px;
    font-weight: 680;
    color: var(--ux-ink-2);
    transition:
      background-color 0.3s var(--ux-ease),
      color 0.3s var(--ux-ease),
      transform 0.4s var(--ux-spring);
  }
  :global(.u023-all:hover) {
    color: var(--ux-danger);
    background: color-mix(in srgb, var(--ux-danger) 10%, var(--ux-surface-2));
  }
  :global(.u023-all:active) {
    transform: scale(0.98);
  }
  :global(.u023-all:focus-visible) {
    outline: 2px solid var(--ux-accent);
    outline-offset: 2px;
  }
</style>
