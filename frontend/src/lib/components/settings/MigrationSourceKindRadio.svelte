<!-- Lucian UX/UI Prompt #015 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#015 -->
<script lang="ts">
  import ShellIcon from '$lib/components/layout/ShellIcon.svelte';
  import { onMount, tick } from 'svelte';
  import type { ArrMigrateKind } from '$lib/api/generated/ArrMigrateKind';

  export interface ArrKindOptionItem {
    value: ArrMigrateKind;
    label: string;
    icon: string;
    defaultPort: number;
  }

  interface Props {
    options: ReadonlyArray<ArrKindOptionItem>;
    value: ArrMigrateKind;
    disabled?: boolean;
    labelId?: string;
    onSelect: (next: ArrMigrateKind) => void;
  }

  let { options, value, disabled = false, labelId = 'arr-kind-label', onSelect }: Props = $props();

  let groupEl = $state<HTMLDivElement | null>(null);
  let optionEls = $state<(HTMLButtonElement | null)[]>([]);
  let frameStyle = $state('left: 0px; top: 0px; width: 0px; height: 0px; opacity: 0;');
  let frameAnimated = $state(false);

  function syncFrame(): void {
    const idx = options.findIndex((item) => item.value === value);
    const el = idx >= 0 ? optionEls[idx] : null;
    if (!el) {
      frameStyle = 'left: 0px; top: 0px; width: 0px; height: 0px; opacity: 0;';
      return;
    }
    frameStyle = `left: ${el.offsetLeft}px; top: ${el.offsetTop}px; width: ${el.offsetWidth}px; height: ${el.offsetHeight}px; opacity: 1;`;
  }

  function choose(next: ArrMigrateKind, moveFocus = false): void {
    onSelect(next);
    void tick().then(() => {
      syncFrame();
      if (moveFocus) {
        const idx = options.findIndex((item) => item.value === next);
        if (idx >= 0) optionEls[idx]?.focus();
      }
    });
  }

  function handleKeydown(event: KeyboardEvent, idx: number): void {
    const delta =
      event.key === 'ArrowDown' || event.key === 'ArrowRight'
        ? 1
        : event.key === 'ArrowUp' || event.key === 'ArrowLeft'
          ? -1
          : 0;
    if (delta !== 0 && options.length > 0) {
      event.preventDefault();
      const nextIdx = (idx + delta + options.length) % options.length;
      choose(options[nextIdx].value, true);
    }
  }

  $effect(() => {
    void value;
    void options.length;
    syncFrame();
  });

  onMount(() => {
    syncFrame();
    let raf2 = 0;
    const raf1 = requestAnimationFrame(() => {
      raf2 = requestAnimationFrame(() => {
        frameAnimated = true;
      });
    });

    let observer: ResizeObserver | null = null;
    if (typeof ResizeObserver !== 'undefined' && groupEl) {
      observer = new ResizeObserver(() => {
        syncFrame();
      });
      observer.observe(groupEl);
    }

    return () => {
      cancelAnimationFrame(raf1);
      if (raf2) cancelAnimationFrame(raf2);
      observer?.disconnect();
    };
  });
</script>

<div class="ux u015">
  <div bind:this={groupEl} class="kind-grid u015-grp" role="radiogroup" aria-labelledby={labelId}>
    <span class="u015-frame" class:is-ready={frameAnimated} style={frameStyle} aria-hidden="true"
    ></span>
    {#each options as option, idx (option.value)}
      {@const selected = value === option.value}
      <button
        bind:this={optionEls[idx]}
        type="button"
        class="u015-opt"
        class:selected
        role="radio"
        aria-checked={selected}
        tabindex={selected ? 0 : -1}
        {disabled}
        onclick={() => choose(option.value, false)}
        onkeydown={(event) => handleKeydown(event, idx)}
      >
        <span class="u015-dot" aria-hidden="true"></span>
        <span class="opt-icon"><ShellIcon name={option.icon} size={18} /></span>
        <span class="u015-txt">
          <b>{option.label}</b>
          <small>DEFAULT :{option.defaultPort}</small>
        </span>
      </button>
    {/each}
  </div>
</div>

<style>
  .u015 {
    position: relative;
    width: 100%;
    max-width: 100%;
    min-width: 0;
  }

  .kind-grid {
    position: relative;
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: var(--cui-space-xs);
  }

  .u015-frame {
    position: absolute;
    border-radius: var(--cui-radius-sm);
    pointer-events: none;
    z-index: 1;
    box-shadow:
      0 0 0 1.5px var(--cui-primary),
      0 14px 28px -18px color-mix(in srgb, var(--cui-primary) 65%, transparent);
    background: linear-gradient(
      135deg,
      color-mix(in srgb, var(--cui-primary) 12%, transparent),
      transparent 72%
    );
  }

  .u015-frame.is-ready {
    transition:
      left 0.55s var(--cui-ease-spring, cubic-bezier(0.34, 1.45, 0.64, 1)),
      top 0.55s var(--cui-ease-spring, cubic-bezier(0.34, 1.45, 0.64, 1)),
      width 0.55s var(--cui-ease-spring, cubic-bezier(0.34, 1.45, 0.64, 1)),
      height 0.55s var(--cui-ease-spring, cubic-bezier(0.34, 1.45, 0.64, 1)),
      opacity 0.2s var(--cui-ease-standard);
  }

  .u015-opt {
    position: relative;
    z-index: 0;
    display: flex;
    align-items: center;
    justify-content: flex-start;
    text-align: left;
    gap: 0.6rem;
    min-height: var(--cui-touch-min);
    padding: 0.6rem 0.75rem;
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-sm);
    background: var(--cui-surface-0);
    color: var(--cui-text-secondary);
    cursor: pointer;
    transition:
      transform 0.4s var(--cui-ease-spring, cubic-bezier(0.34, 1.45, 0.64, 1)),
      border-color var(--cui-duration-fast) var(--cui-ease-standard),
      background var(--cui-duration-fast) var(--cui-ease-standard),
      color var(--cui-duration-fast) var(--cui-ease-standard);
  }

  .u015-opt:hover:not(:disabled) {
    border-color: color-mix(in srgb, var(--cui-primary) 40%, var(--cui-glass-border));
    background: var(--cui-surface-hover);
    color: var(--cui-text-primary);
  }

  .u015-opt.selected {
    border-color: var(--cui-primary);
    background: color-mix(in srgb, var(--cui-primary) 10%, var(--cui-surface-0));
    color: var(--cui-text-primary);
  }

  .u015-opt:active:not(:disabled) {
    transform: scale(0.98);
  }

  .u015-opt:focus-visible {
    outline: 2px solid var(--cui-primary);
    outline-offset: 3px;
  }

  .u015-opt:disabled {
    opacity: 0.5;
    cursor: not-allowed;
  }

  .opt-icon {
    font-size: 1rem;
    color: var(--cui-primary);
    flex: none;
  }

  .u015-dot {
    position: relative;
    width: 18px;
    height: 18px;
    flex: none;
    border-radius: 50%;
    box-shadow: inset 0 0 0 2px
      color-mix(in srgb, var(--cui-text-tertiary) 55%, var(--cui-glass-border));
    transition: box-shadow 0.3s var(--cui-ease-standard);
  }

  .u015-dot::after {
    content: '';
    position: absolute;
    inset: 4px;
    border-radius: 50%;
    background: var(--cui-primary);
    transform: scale(0);
    transition: transform 0.45s var(--cui-ease-spring, cubic-bezier(0.34, 1.45, 0.64, 1));
  }

  .u015-opt[aria-checked='true'] .u015-dot {
    box-shadow: inset 0 0 0 2px var(--cui-primary);
  }

  .u015-opt[aria-checked='true'] .u015-dot::after {
    transform: scale(1);
  }

  .u015-txt {
    display: flex;
    flex-direction: column;
    gap: 0.15rem;
    min-width: 0;
  }

  .u015-txt b {
    font: 700 0.76rem/1.2 var(--cui-font-mono);
    letter-spacing: 0.04em;
    color: var(--cui-text-primary);
  }

  .u015-txt small {
    font: 600 0.62rem/1.1 var(--cui-font-mono);
    letter-spacing: 0.08em;
    font-variant-numeric: tabular-nums;
    color: var(--cui-text-tertiary);
  }

  .u015-opt[aria-checked='true'] .u015-txt small {
    color: var(--cui-primary);
  }

  @media (max-width: 520px) {
    .kind-grid {
      grid-template-columns: minmax(0, 1fr);
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .u015-frame.is-ready,
    .u015-opt,
    .u015-dot,
    .u015-dot::after {
      transition: none;
    }
  }
</style>
