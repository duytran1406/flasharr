<!-- Lucian UX/UI Prompt #015 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#015 -->
<script lang="ts">
  import { ListPlus, SlidersHorizontal } from 'lucide-svelte';
  import { onMount, tick } from 'svelte';
  import { Badge, Button } from '@media-set/core-ui';
  import type { BadgeVariant } from '@media-set/core-ui';

  export interface PresetCardItem {
    name: string;
    shortTag: string;
    badgeVariant: BadgeVariant;
    summary: string;
    cutoff: string;
    rungsCount: number;
    installedProfileId: number | null;
  }

  interface Props {
    presets: PresetCardItem[];
    disabled?: boolean;
    onConfigureInstalled: (profileId: number) => void;
    onCreateFromPreset: (presetName: string) => void;
  }

  let { presets, disabled = false, onConfigureInstalled, onCreateFromPreset }: Props = $props();

  let selectedName = $state('');
  let groupEl = $state<HTMLDivElement | null>(null);
  let optionEls = $state<(HTMLButtonElement | null)[]>([]);
  let frameStyle = $state('left: 0px; top: 0px; width: 0px; height: 0px; opacity: 0;');
  let animateFrame = $state(false);

  const activeIndex = $derived.by(() => {
    if (presets.length === 0) return -1;
    const found = presets.findIndex((p) => p.name === selectedName);
    if (found >= 0) return found;
    const vietIdx = presets.findIndex((p) => p.name === 'Vietnamese VIP Preferred');
    return vietIdx >= 0 ? vietIdx : 0;
  });

  const activePreset = $derived(activeIndex >= 0 ? presets[activeIndex] : null);

  function syncFramePosition() {
    const el = activeIndex >= 0 ? optionEls[activeIndex] : null;
    if (!el) {
      frameStyle = 'left: 0px; top: 0px; width: 0px; height: 0px; opacity: 0;';
      return;
    }
    frameStyle = `left: ${el.offsetLeft}px; top: ${el.offsetTop}px; width: ${el.offsetWidth}px; height: ${el.offsetHeight}px; opacity: 1;`;
  }

  function chooseIndex(nextIdx: number, moveFocus = false) {
    if (presets.length === 0) return;
    const wrapped = (nextIdx + presets.length) % presets.length;
    selectedName = presets[wrapped].name;
    void tick().then(() => {
      syncFramePosition();
      if (moveFocus) {
        optionEls[wrapped]?.focus();
      }
    });
  }

  function handleOptionKeydown(event: KeyboardEvent, idx: number) {
    const delta =
      event.key === 'ArrowDown' || event.key === 'ArrowRight'
        ? 1
        : event.key === 'ArrowUp' || event.key === 'ArrowLeft'
          ? -1
          : 0;
    if (delta !== 0) {
      event.preventDefault();
      chooseIndex(idx + delta, true);
    }
  }

  function triggerPresetAction() {
    if (!activePreset || disabled) return;
    if (activePreset.installedProfileId !== null) {
      onConfigureInstalled(activePreset.installedProfileId);
    } else {
      onCreateFromPreset(activePreset.name);
    }
  }

  $effect(() => {
    void activeIndex;
    void presets.length;
    syncFramePosition();
  });

  onMount(() => {
    syncFramePosition();
    let raf2 = 0;
    const raf1 = requestAnimationFrame(() => {
      raf2 = requestAnimationFrame(() => {
        animateFrame = true;
      });
    });

    let observer: ResizeObserver | null = null;
    if (typeof ResizeObserver !== 'undefined' && groupEl) {
      observer = new ResizeObserver(() => {
        syncFramePosition();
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
  <div
    bind:this={groupEl}
    class="u015-grp"
    role="radiogroup"
    aria-label="Built-in quality profile presets"
  >
    <span class="u015-frame" class:is-ready={animateFrame} style={frameStyle} aria-hidden="true"
    ></span>

    {#each presets as preset, idx (preset.name)}
      {@const isSelected = idx === activeIndex}
      {@const isInstalled = preset.installedProfileId !== null}
      <button
        bind:this={optionEls[idx]}
        type="button"
        class="u015-opt"
        class:installed={isInstalled}
        role="radio"
        aria-checked={isSelected}
        tabindex={isSelected ? 0 : -1}
        {disabled}
        onclick={() => chooseIndex(idx, false)}
        onkeydown={(event) => handleOptionKeydown(event, idx)}
      >
        <div class="u015-top">
          <span class="u015-dot" aria-hidden="true"></span>
          <Badge variant={preset.badgeVariant} size="xs" text={preset.shortTag} />
          <span class="u015-price">
            <b>{preset.cutoff}</b>
            <small>{isInstalled ? 'SEEDED' : `${preset.rungsCount} RUNGS`}</small>
          </span>
        </div>

        <span class="u015-txt">
          <b>{preset.name}</b>
          <small>{preset.summary}</small>
        </span>
      </button>
    {/each}
  </div>

  {#if activePreset}
    <div class="u015-cta" aria-live="polite">
      <div class="u015-cta-copy">
        <span class="u015-sel">{activePreset.name}</span>
        <b class="u015-sum">
          CUTOFF · {activePreset.cutoff} · {activePreset.rungsCount} RUNGS
        </b>
      </div>

      <div class="u015-cta-actions">
        {#if activePreset.installedProfileId !== null}
          <Button variant="ghost" size="sm" {disabled} onclick={triggerPresetAction}
            ><SlidersHorizontal size={16} aria-hidden="true" />
            Configure Seeded
          </Button>
        {:else}
          <Button variant="secondary" size="sm" {disabled} onclick={triggerPresetAction}
            ><ListPlus size={16} aria-hidden="true" />
            Create from Preset
          </Button>
        {/if}
      </div>
    </div>
  {/if}
</div>

<style>
  .u015 {
    position: relative;
    width: 100%;
    max-width: 100%;
    min-width: 0;
  }

  .u015-grp {
    position: relative;
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(225px, 1fr));
    gap: var(--cui-space-sm);
  }

  .u015-frame {
    position: absolute;
    border-radius: var(--cui-radius-md);
    pointer-events: none;
    z-index: 1;
    box-shadow:
      0 0 0 1.5px var(--cui-primary),
      0 14px 32px -18px color-mix(in srgb, var(--cui-primary) 65%, transparent);
    background: linear-gradient(
      135deg,
      color-mix(in srgb, var(--cui-primary) 11%, transparent),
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
    flex-direction: column;
    align-items: stretch;
    gap: var(--cui-space-xs);
    width: 100%;
    min-width: 0;
    min-height: var(--cui-touch-min);
    padding: var(--cui-space-sm) var(--cui-space-md);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-md);
    background: color-mix(in srgb, var(--cui-surface-2) 86%, transparent);
    color: var(--cui-text-primary);
    text-align: left;
    cursor: pointer;
    transition:
      transform 0.4s var(--cui-ease-spring, cubic-bezier(0.34, 1.45, 0.64, 1)),
      border-color 0.25s var(--cui-ease-standard),
      background 0.25s var(--cui-ease-standard);
  }

  .u015-opt.installed {
    border-color: color-mix(in srgb, var(--cui-primary) 26%, var(--cui-glass-border));
  }

  .u015-opt:hover:not(:disabled) {
    border-color: color-mix(in srgb, var(--cui-primary) 46%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-surface-3) 82%, transparent);
  }

  .u015-opt:active:not(:disabled) {
    transform: scale(0.985);
  }

  .u015-opt:focus-visible {
    outline: 2px solid var(--cui-primary);
    outline-offset: 3px;
  }

  .u015-opt:disabled {
    opacity: 0.55;
    cursor: not-allowed;
  }

  .u015-top {
    display: flex;
    align-items: center;
    gap: var(--cui-space-xs);
    width: 100%;
    min-width: 0;
  }

  .u015-dot {
    position: relative;
    width: 20px;
    height: 20px;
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

  .u015-price {
    margin-left: auto;
    text-align: right;
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    color: var(--cui-text-tertiary);
    transition: color 0.35s var(--cui-ease-standard);
  }

  .u015-price b {
    display: block;
    font-size: 0.72rem;
    font-weight: 700;
    letter-spacing: 0.04em;
  }

  .u015-price small {
    display: block;
    font-size: 0.62rem;
    letter-spacing: 0.08em;
  }

  .u015-opt[aria-checked='true'] .u015-price {
    color: var(--cui-primary);
  }

  .u015-txt {
    display: flex;
    flex-direction: column;
    gap: 0.25rem;
    min-width: 0;
  }

  .u015-txt b {
    font-family: var(--cui-font-heading);
    font-size: var(--cui-text-base);
    font-weight: 700;
    color: var(--cui-text-primary);
  }

  .u015-txt small {
    display: block;
    font-family: var(--cui-font-body);
    font-size: var(--cui-text-xs);
    line-height: 1.45;
    color: var(--cui-text-secondary);
  }

  .u015-cta {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--cui-space-sm);
    margin-top: var(--cui-space-xs);
    padding: 0.55rem 0.75rem;
    border: 1px solid var(--cui-glass-border);
    background: color-mix(in srgb, var(--cui-surface-1) 80%, transparent);
  }

  .u015-cta-copy {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.5rem;
    min-width: 0;
  }

  .u015-sel {
    font-family: var(--cui-font-heading);
    font-size: var(--cui-text-sm);
    font-weight: 700;
    color: var(--cui-text-primary);
  }

  .u015-sum {
    font-family: var(--cui-font-mono);
    font-size: 0.7rem;
    font-weight: 700;
    letter-spacing: 0.08em;
    font-variant-numeric: tabular-nums;
    color: var(--cui-primary);
  }

  .u015-cta-actions {
    display: flex;
    align-items: center;
    gap: var(--cui-space-xs);
  }

  @media (prefers-reduced-motion: reduce) {
    .u015-frame.is-ready,
    .u015-opt,
    .u015-dot,
    .u015-dot::after,
    .u015-price {
      transition: none;
    }
  }
</style>
