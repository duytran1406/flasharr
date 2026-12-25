<!-- Lucian UX/UI Prompt #015 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#015 -->
<script lang="ts">
  import { onMount, tick } from 'svelte';

  export interface LucianRadioCardOption {
    value: string;
    title: string;
    badge?: string;
    subtitle?: string;
    meta?: string;
    metaSub?: string;
    iconGradient?: string;
    iconPath?: string;
    disabled?: boolean;
  }

  interface Props {
    options: LucianRadioCardOption[];
    value?: string;
    ariaLabel?: string;
    columns?: 1 | 2 | 3;
    footerLabel?: string;
    footerValue?: string;
    onchange?: (value: string) => void;
  }

  let {
    options,
    value = $bindable(''),
    ariaLabel = 'Options',
    columns = 1,
    footerLabel,
    footerValue,
    onchange,
  }: Props = $props();

  let root: HTMLDivElement | undefined = $state();
  let grpEl: HTMLDivElement | undefined = $state();
  let frameEl: HTMLSpanElement | undefined = $state();
  let optEls: Array<HTMLButtonElement | undefined> = $state([]);

  function placeFrame(animate = true) {
    if (!frameEl || !grpEl) return;
    const idx = Math.max(
      0,
      options.findIndex((o) => o.value === value)
    );
    const el = optEls[idx];
    if (!el) return;
    if (!animate) frameEl.style.transition = 'none';
    frameEl.style.top = `${el.offsetTop}px`;
    frameEl.style.left = `${el.offsetLeft}px`;
    frameEl.style.width = `${el.offsetWidth}px`;
    frameEl.style.height = `${el.offsetHeight}px`;
    if (!animate) {
      void frameEl.offsetWidth;
      frameEl.style.transition = '';
    }
  }

  function choose(opt: LucianRadioCardOption, focus = false, idx?: number) {
    if (opt.disabled) return;
    value = opt.value;
    onchange?.(opt.value);
    placeFrame(true);
    if (focus && typeof idx === 'number') {
      optEls[idx]?.focus();
    }
  }

  function handleKeydown(e: KeyboardEvent, i: number) {
    const d =
      e.key === 'ArrowDown' || e.key === 'ArrowRight'
        ? 1
        : e.key === 'ArrowUp' || e.key === 'ArrowLeft'
          ? -1
          : 0;
    if (!d) return;
    e.preventDefault();
    const len = options.length;
    for (let step = 1; step <= len; step++) {
      const nextIdx = (i + d * step + len) % len;
      if (!options[nextIdx].disabled) {
        choose(options[nextIdx], true, nextIdx);
        break;
      }
    }
  }

  $effect(() => {
    void value;
    void options.length;
    tick().then(() => placeFrame(true));
  });

  onMount(() => {
    let raf1 = 0;
    let raf2 = 0;
    const ro = new ResizeObserver(() => placeFrame(false));
    if (grpEl) ro.observe(grpEl);
    tick().then(() => {
      placeFrame(false);
      raf1 = requestAnimationFrame(() => {
        raf2 = requestAnimationFrame(() => placeFrame(true));
      });
    });
    return () => {
      cancelAnimationFrame(raf1);
      cancelAnimationFrame(raf2);
      ro.disconnect();
    };
  });
</script>

<div bind:this={root} class="ux u015">
  <div
    bind:this={grpEl}
    class="u015-grp"
    class:is-grid-2={columns === 2}
    class:is-grid-3={columns === 3}
    role="radiogroup"
    aria-label={ariaLabel}
  >
    <span bind:this={frameEl} class="u015-frame" aria-hidden="true"></span>
    {#each options as opt, i (opt.value)}
      {@const checked = opt.value === value}
      <button
        bind:this={optEls[i]}
        class="u015-opt"
        type="button"
        role="radio"
        aria-checked={checked}
        tabindex={checked ? 0 : -1}
        disabled={opt.disabled}
        onclick={() => choose(opt)}
        onkeydown={(e) => handleKeydown(e, i)}
      >
        <span class="u015-dot" aria-hidden="true"></span>
        {#if opt.iconPath}
          <span
            class="u015-ic"
            style:--g={opt.iconGradient ?? 'linear-gradient(140deg, var(--ux-accent), var(--ux-accent-2))'}
            aria-hidden="true"
          >
            <svg viewBox="0 0 24 24"><path d={opt.iconPath} /></svg>
          </span>
        {/if}
        <span class="u015-txt">
          <b>
            {opt.title}
            {#if opt.badge}<em>{opt.badge}</em>{/if}
          </b>
          {#if opt.subtitle}<small>{opt.subtitle}</small>{/if}
        </span>
        {#if opt.meta}
          <span class="u015-price">
            <b>{opt.meta}</b>
            {#if opt.metaSub}<small>{opt.metaSub}</small>{/if}
          </span>
        {/if}
      </button>
    {/each}
  </div>
  {#if footerLabel || footerValue}
    <p class="u015-cta" aria-live="polite">
      <span class="u015-sel">{footerLabel ?? ''}</span>
      {#if footerValue}<b class="u015-sum">{footerValue}</b>{/if}
    </p>
  {/if}
</div>

<style>
  :global(.u015) {
    position: relative;
    width: 100%;
    max-width: 100%;
  }
  :global(.u015-grp) {
    position: relative;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  :global(.u015-grp.is-grid-2) {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }
  :global(.u015-grp.is-grid-3) {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
  }
  @media (max-width: 640px) {
    :global(.u015-grp.is-grid-2),
    :global(.u015-grp.is-grid-3) {
      grid-template-columns: 1fr;
    }
  }
  :global(.u015-frame) {
    position: absolute;
    left: 0;
    top: 0;
    width: 0;
    height: 0;
    border-radius: 18px;
    pointer-events: none;
    z-index: 1;
    box-shadow:
      0 0 0 2px var(--ux-accent),
      0 14px 30px -18px color-mix(in srgb, var(--ux-accent) 70%, transparent);
    background: linear-gradient(
      135deg,
      color-mix(in srgb, var(--ux-accent) 9%, transparent),
      transparent 70%
    );
    transition:
      top 0.55s var(--ux-spring),
      left 0.55s var(--ux-spring),
      width 0.55s var(--ux-spring),
      height 0.55s var(--ux-spring);
  }
  :global(.u015-opt) {
    position: relative;
    display: flex;
    align-items: center;
    gap: 12px;
    width: 100%;
    padding: 14px 16px;
    border: 0;
    border-radius: 18px;
    background: var(--ux-surface-2);
    color: var(--ux-ink);
    text-align: left;
    box-shadow: 0 0 0 1px var(--ux-line);
    transition:
      transform 0.4s var(--ux-spring),
      box-shadow 0.3s var(--ux-ease);
  }
  :global(.u015-opt:hover:not(:disabled)) {
    box-shadow: 0 0 0 1px var(--ux-line-2);
  }
  :global(.u015-opt:active:not(:disabled)) {
    transform: scale(0.98);
  }
  :global(.u015-opt:disabled) {
    opacity: 0.45;
    cursor: not-allowed;
  }
  :global(.u015-opt:focus-visible) {
    outline: 2px solid var(--ux-accent);
    outline-offset: 4px;
  }
  :global(.u015-dot) {
    position: relative;
    width: 22px;
    height: 22px;
    flex: none;
    border-radius: 50%;
    box-shadow: inset 0 0 0 2px var(--ux-line-2);
    transition: box-shadow 0.3s var(--ux-ease);
  }
  :global(.u015-dot::after) {
    content: '';
    position: absolute;
    inset: 5px;
    border-radius: 50%;
    background: var(--ux-accent);
    transform: scale(0);
    transition: transform 0.45s var(--ux-spring);
  }
  :global(.u015-opt[aria-checked='true'] .u015-dot) {
    box-shadow: inset 0 0 0 2px var(--ux-accent);
  }
  :global(.u015-opt[aria-checked='true'] .u015-dot::after) {
    transform: scale(1);
  }
  :global(.u015-ic) {
    width: 38px;
    height: 38px;
    flex: none;
    border-radius: 12px;
    display: grid;
    place-items: center;
    color: var(--ux-accent-ink);
    background: var(--g);
  }
  :global(.u015-ic svg) {
    width: 19px;
    height: 19px;
    fill: none;
    stroke: currentColor;
    stroke-width: 2;
    stroke-linecap: round;
    stroke-linejoin: round;
  }
  :global(.u015-txt) {
    flex: 1;
    min-width: 0;
  }
  :global(.u015-txt b) {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
    font-size: 14.5px;
    font-weight: 720;
    letter-spacing: -0.02em;
  }
  :global(.u015-txt em) {
    font-style: normal;
    font-size: 10.5px;
    font-weight: 750;
    padding: 2px 7px;
    border-radius: 999px;
    background: var(--ux-accent-soft);
    color: var(--ux-accent);
  }
  :global(.u015-txt small) {
    display: block;
    margin-top: 3px;
    font-size: 12.5px;
    color: var(--ux-ink-3);
    line-height: 1.35;
  }
  :global(.u015-price) {
    text-align: right;
    font-variant-numeric: tabular-nums;
    color: var(--ux-ink-3);
    transition: color 0.35s var(--ux-ease);
    flex: none;
  }
  :global(.u015-price b) {
    display: block;
    font-size: 14px;
    font-weight: 760;
    letter-spacing: -0.02em;
  }
  :global(.u015-price small) {
    font-size: 11px;
  }
  :global(.u015-opt[aria-checked='true'] .u015-price) {
    color: var(--ux-ink);
  }
  :global(.u015-cta) {
    display: flex;
    align-items: center;
    justify-content: space-between;
    margin: 12px 0 0;
    padding: 0 4px;
    font-size: 13px;
    color: var(--ux-ink-2);
  }
  :global(.u015-cta b) {
    color: var(--ux-ink);
    font-variant-numeric: tabular-nums;
  }
</style>
