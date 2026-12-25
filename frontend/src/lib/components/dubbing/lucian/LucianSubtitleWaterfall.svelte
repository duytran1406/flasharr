<!-- Lucian UX/UI Prompt #411 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#411 -->
<script lang="ts">
  import { onDestroy } from 'svelte';
  import { AlertTriangle, CheckCircle2, ChevronRight } from 'lucide-svelte';

  export interface SubtitleWaterfallValue {
    prefer_sidecar_embedded: boolean;
    enable_flasharr_search: boolean;
    enable_asr_fallback: boolean;
  }

  interface Props {
    waterfall: SubtitleWaterfallValue;
    embeddedCount?: number;
    canFindSubtitles?: boolean;
    onChange: (next: SubtitleWaterfallValue) => void;
    onFindSubtitles?: () => void;
  }

  let {
    waterfall,
    embeddedCount = 0,
    canFindSubtitles = false,
    onChange,
    onFindSubtitles,
  }: Props = $props();

  const keys: Array<keyof SubtitleWaterfallValue> = [
    'prefer_sidecar_embedded',
    'enable_flasharr_search',
    'enable_asr_fallback',
  ];

  let allInput = $state<HTMLInputElement | null>(null);
  let cascadeGen = 0;
  let timers: ReturnType<typeof setTimeout>[] = [];

  const activeCount = $derived(
    Number(waterfall.prefer_sidecar_embedded) +
      Number(waterfall.enable_flasharr_search) +
      Number(waterfall.enable_asr_fallback),
  );
  const allChecked = $derived(activeCount === 3);
  const someChecked = $derived(activeCount > 0 && activeCount < 3);
  const meetsMinimum = $derived(activeCount >= 1);

  $effect(() => {
    if (!allInput) return;
    allInput.checked = allChecked;
    allInput.indeterminate = someChecked;
  });

  function clearTimers() {
    for (const t of timers) clearTimeout(t);
    timers = [];
  }

  onDestroy(clearTimers);

  function prefersReducedMotion(): boolean {
    if (typeof window === 'undefined' || typeof window.matchMedia !== 'function') return false;
    return window.matchMedia('(prefers-reduced-motion: reduce)').matches;
  }

  function handleMasterChange() {
    clearTimers();
    const gen = ++cascadeGen;
    const delay = prefersReducedMotion() ? 0 : 110;

    if (!allChecked) {
      // Cascade all 3 ON in priority order
      let draft: SubtitleWaterfallValue = { ...waterfall };
      keys.forEach((key, idx) => {
        const t = setTimeout(() => {
          if (gen !== cascadeGen) return;
          draft = { ...draft, [key]: true };
          onChange(draft);
        }, idx * delay);
        timers.push(t);
      });
    } else {
      // When all 3 are ON, cascade #3 and #2 OFF while keeping #1 ON (minimum 1 requirement)
      let draft: SubtitleWaterfallValue = { ...waterfall };
      const offKeys: Array<keyof SubtitleWaterfallValue> = [
        'enable_asr_fallback',
        'enable_flasharr_search',
      ];
      offKeys.forEach((key, idx) => {
        const t = setTimeout(() => {
          if (gen !== cascadeGen) return;
          draft = { ...draft, [key]: false };
          onChange(draft);
        }, idx * delay);
        timers.push(t);
      });
    }
  }

  function handleItemChange(key: keyof SubtitleWaterfallValue, checked: boolean) {
    clearTimers();
    cascadeGen += 1;
    onChange({ ...waterfall, [key]: checked });
  }
</script>

<div class="ux u411-wrap">
  <div class="u411-s">
    <label class="u411-r u411-all">
      <input
        bind:this={allInput}
        type="checkbox"
        checked={allChecked}
        aria-label="Enable all subtitle sources"
        onchange={handleMasterChange}
      />
      <span class="u411-cb" aria-hidden="true">
        <svg viewBox="0 0 24 24">
          <rect class="bg" x="1" y="1" width="22" height="22" rx="6" />
          <path class="ck" d="M6.5 12.5l3.8 3.8 7.5-8" />
          <path class="dash" d="M7.5 12h9" />
        </svg>
      </span>
      <span class="u411-nm">Enable all subtitle sources</span>
      <span class="u411-count mono">{activeCount}/3</span>
    </label>

    <div class="u411-row">
      <label class="u411-r">
        <input
          type="checkbox"
          checked={waterfall.prefer_sidecar_embedded}
          onchange={(e) =>
            handleItemChange(
              'prefer_sidecar_embedded',
              (e.currentTarget as HTMLInputElement).checked,
            )}
        />
        <span class="u411-cb" aria-hidden="true">
          <svg viewBox="0 0 20 20">
            <path class="ck" d="M4.6 10.4l3.6 3.6 7.2-7.8" />
          </svg>
        </span>
        <span class="u411-tag mono">#1</span>
        <span class="u411-nm">Local &amp; embedded subtitles</span>
        {#if embeddedCount > 0}
          <span class="u411-pill mono">{embeddedCount} found</span>
        {/if}
      </label>
      {#if canFindSubtitles && onFindSubtitles}
        <button
          type="button"
          class="u411-v"
          title="Find Subtitles"
          aria-label="Find Subtitles"
          onclick={onFindSubtitles}
        >
          <ChevronRight size={14} aria-hidden="true" />
        </button>
      {/if}
    </div>

    <div class="u411-row">
      <label class="u411-r">
        <input
          type="checkbox"
          checked={waterfall.enable_flasharr_search}
          onchange={(e) =>
            handleItemChange(
              'enable_flasharr_search',
              (e.currentTarget as HTMLInputElement).checked,
            )}
        />
        <span class="u411-cb" aria-hidden="true">
          <svg viewBox="0 0 20 20">
            <path class="ck" d="M4.6 10.4l3.6 3.6 7.2-7.8" />
          </svg>
        </span>
        <span class="u411-tag mono">#2</span>
        <span class="u411-nm">Auto-search Flasharr subtitles</span>
      </label>
    </div>

    <div class="u411-row">
      <label class="u411-r">
        <input
          type="checkbox"
          checked={waterfall.enable_asr_fallback}
          onchange={(e) =>
            handleItemChange(
              'enable_asr_fallback',
              (e.currentTarget as HTMLInputElement).checked,
            )}
        />
        <span class="u411-cb" aria-hidden="true">
          <svg viewBox="0 0 20 20">
            <path class="ck" d="M4.6 10.4l3.6 3.6 7.2-7.8" />
          </svg>
        </span>
        <span class="u411-tag u411-opt mono">#3</span>
        <span class="u411-nm">Whisper ASR fallback</span>
      </label>
    </div>

    <div
      class="u411-status"
      class:is-ready={meetsMinimum}
      class:is-missing={!meetsMinimum}
      role="status"
      aria-live="polite"
    >
      {#if meetsMinimum}
        <CheckCircle2 size={13} aria-hidden="true" />
        <span>{activeCount} of 3 sources active · min. 1 required</span>
      {:else}
        <AlertTriangle size={13} aria-hidden="true" />
        <span>Select at least 1 subtitle source to continue</span>
      {/if}
    </div>
  </div>
</div>

<style>
  .u411-wrap {
    width: 100%;
    min-width: 0;
  }
  .u411-s {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .u411-row {
    display: flex;
    align-items: center;
    gap: 2px;
  }
  .u411-r {
    position: relative;
    flex: 1;
    display: flex;
    align-items: center;
    gap: 9px;
    min-width: 0;
    min-height: 36px;
    padding: 0 8px;
    border-radius: 6px;
    font-size: 0.78rem;
    color: var(--ux-ink, var(--cui-text-primary));
    cursor: pointer;
    transition: background 0.18s ease;
  }
  .u411-r:hover {
    background: var(--ux-surface-2, var(--cui-surface-hover));
  }
  .u411-r input {
    position: absolute;
    left: 8px;
    top: 50%;
    width: 1px;
    height: 1px;
    margin: 0;
    opacity: 0;
    pointer-events: none;
  }
  .u411-all {
    min-height: 40px;
    margin-bottom: 4px;
    background: color-mix(in srgb, var(--ux-surface-2, var(--cui-surface-1)) 85%, transparent);
    border: 1px solid var(--ux-line, var(--cui-line));
    font-size: 0.8rem;
    font-weight: 600;
  }
  .u411-all:hover {
    border-color: color-mix(in srgb, var(--ux-accent, var(--cui-primary)) 45%, var(--ux-line, var(--cui-line)));
  }
  .u411-cb {
    position: relative;
    width: 18px;
    height: 18px;
    flex: none;
    display: grid;
    place-items: center;
  }
  .u411-cb svg {
    width: 18px;
    height: 18px;
    overflow: visible;
    fill: none;
    stroke-linecap: round;
    stroke-linejoin: round;
  }
  .u411-cb .ck {
    stroke: var(--ux-line-2, var(--cui-line-strong, var(--cui-line)));
    stroke-width: 2.2;
    stroke-dasharray: 14;
    transition: stroke 0.2s ease;
  }
  .u411-r input:checked + .u411-cb .ck {
    stroke: var(--ux-accent, var(--cui-primary));
    animation: u411-draw 0.32s var(--ux-ease, cubic-bezier(0.22, 1, 0.36, 1));
  }
  @keyframes u411-draw {
    from {
      stroke-dashoffset: 14;
    }
  }
  .u411-all .u411-cb,
  .u411-all .u411-cb svg {
    width: 20px;
    height: 20px;
  }
  .u411-all .bg {
    fill: var(--ux-surface, var(--cui-surface-0));
    stroke: var(--ux-line-2, var(--cui-line-strong, var(--cui-line)));
    stroke-width: 1.6;
    transform-origin: 12px 12px;
    transition: fill 0.2s ease, stroke 0.2s ease;
  }
  .u411-all .ck,
  .u411-all .dash {
    stroke: transparent;
    stroke-width: 2.4;
    transition: stroke 0.2s ease;
  }
  .u411-all input:checked + .u411-cb .bg,
  .u411-all input:indeterminate + .u411-cb .bg {
    fill: var(--ux-accent, var(--cui-primary));
    stroke: var(--ux-accent, var(--cui-primary));
  }
  .u411-all input:checked + .u411-cb .bg {
    animation: u411-pop 0.4s var(--ux-spring, cubic-bezier(0.34, 1.56, 0.64, 1));
  }
  .u411-all input:checked + .u411-cb .ck,
  .u411-all input:indeterminate + .u411-cb .dash {
    stroke: var(--ux-accent-ink, #061018);
  }
  @keyframes u411-pop {
    40% {
      transform: scale(1.16);
    }
  }
  .u411-r input:focus-visible + .u411-cb {
    outline: 2px solid var(--ux-accent, var(--cui-primary));
    outline-offset: 2px;
    border-radius: 4px;
  }
  .u411-tag {
    font-size: 0.7rem;
    font-weight: 700;
    color: var(--ux-accent, var(--cui-primary));
    flex-shrink: 0;
  }
  .u411-tag.u411-opt {
    color: var(--ux-ink-3, var(--cui-text-secondary));
  }
  .u411-nm {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .u411-count {
    margin-left: auto;
    font-size: 0.7rem;
    color: var(--ux-ink-2, var(--cui-text-secondary));
  }
  .u411-pill {
    margin-left: auto;
    font-size: 0.66rem;
    padding: 0.1rem 0.38rem;
    border: 1px solid color-mix(in srgb, var(--ux-accent, var(--cui-primary)) 35%, var(--ux-line, var(--cui-line)));
    color: var(--ux-accent, var(--cui-primary));
    background: color-mix(in srgb, var(--ux-accent, var(--cui-primary)) 10%, transparent);
    flex-shrink: 0;
  }
  .u411-v {
    width: 28px;
    height: 28px;
    flex: none;
    display: grid;
    place-items: center;
    border: 0;
    border-radius: 6px;
    background: transparent;
    color: var(--ux-ink-3, var(--cui-text-secondary));
    cursor: pointer;
    transition: background 0.18s ease, color 0.18s ease, transform 0.2s ease;
  }
  .u411-v:hover {
    background: var(--ux-surface-2, var(--cui-surface-hover));
    color: var(--ux-accent, var(--cui-primary));
    transform: translateX(2px);
  }
  .u411-status {
    margin-top: 6px;
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 0.42rem 0.65rem;
    border-radius: 5px;
    font-size: 0.72rem;
    font-weight: 600;
    transition: background 0.2s ease, border-color 0.2s ease, color 0.2s ease;
  }
  .u411-status.is-ready {
    border: 1px solid color-mix(in srgb, var(--ux-mint, var(--cui-success)) 38%, var(--ux-line, var(--cui-line)));
    background: color-mix(in srgb, var(--ux-mint, var(--cui-success)) 10%, transparent);
    color: var(--ux-mint, var(--cui-success));
  }
  .u411-status.is-missing {
    border: 1px solid color-mix(in srgb, var(--ux-danger, var(--cui-danger)) 50%, var(--ux-line, var(--cui-line)));
    background: color-mix(in srgb, var(--ux-danger, var(--cui-danger)) 10%, transparent);
    color: var(--ux-danger, var(--cui-danger));
  }
  @media (prefers-reduced-motion: reduce) {
    .u411-r,
    .u411-cb .ck,
    .u411-all .bg,
    .u411-v,
    .u411-status {
      transition: none;
      animation: none;
    }
    .u411-r input:checked + .u411-cb .ck,
    .u411-all input:checked + .u411-cb .bg {
      animation: none;
    }
  }
</style>
