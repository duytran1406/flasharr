<!-- Lucian UX/UI Prompt #072 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#072 -->
<script lang="ts">
  import { onMount } from 'svelte';

  export interface LucianInlineAlertItem {
    id: string;
    tone: 'danger' | 'warn' | 'accent' | 'mint';
    title: string;
    message: string;
    details?: string;
    progress?: number;
    dismissible?: boolean;
  }

  interface Props {
    alerts: LucianInlineAlertItem[];
    headerTitle?: string;
    emptyTitle?: string;
    restoreLabel?: string;
    ondismiss?: (id: string) => void;
    onrestore?: () => void;
  }

  let {
    alerts,
    headerTitle,
    emptyTitle = 'All clear',
    restoreLabel = 'Show alerts again',
    ondismiss,
    onrestore,
  }: Props = $props();

  let root: HTMLDivElement | undefined = $state();
  let dismissedIds = $state<Set<string>>(new Set());
  let expandedIds = $state<Set<string>>(new Set());

  let visibleCount = $derived(alerts.filter((a) => !dismissedIds.has(a.id)).length);
  let allClear = $derived(alerts.length > 0 && visibleCount === 0);

  function colorVar(tone: LucianInlineAlertItem['tone']): string {
    if (tone === 'danger') return 'var(--ux-danger)';
    if (tone === 'warn') return 'var(--ux-warn)';
    if (tone === 'mint') return 'var(--ux-mint)';
    return 'var(--ux-accent)';
  }

  function dismiss(id: string) {
    const next = new Set(dismissedIds);
    next.add(id);
    dismissedIds = next;
    ondismiss?.(id);
  }

  function toggleDetails(id: string) {
    const next = new Set(expandedIds);
    if (next.has(id)) next.delete(id);
    else next.add(id);
    expandedIds = next;
  }

  function restoreAll() {
    dismissedIds = new Set();
    onrestore?.();
  }

  onMount(() => {
    return () => {};
  });
</script>

<div bind:this={root} class="ux u072" class:is-clear={allClear}>
  {#if headerTitle}
    <div class="u072-head">
      <b>{headerTitle}</b>
      <small class="u072-n" aria-live="polite">
        {visibleCount > 0 ? visibleCount : ''}
      </small>
    </div>
  {/if}

  <ul class="u072-list">
    {#each alerts as a (a.id)}
      {@const gone = dismissedIds.has(a.id)}
      {@const expanded = expandedIds.has(a.id)}
      <li class="u072-it" class:gone>
        <div>
          <div
            class="u072-a"
            role={a.tone === 'danger' ? 'alert' : 'status'}
            style:--c={colorVar(a.tone)}
          >
            <span class="u072-ic" aria-hidden="true">
              {#if a.tone === 'danger'}
                <svg viewBox="0 0 16 16"><path d="M8 4.5v4M8 11.2h.01" /></svg>
              {:else if a.tone === 'warn'}
                <svg viewBox="0 0 16 16"><path d="M8 2.5l6 10.5H2zM8 7v2.5M8 11.3h.01" /></svg>
              {:else if a.tone === 'mint'}
                <svg viewBox="0 0 16 16"><path d="M4 8.4l2.6 2.6L12 5.5" /></svg>
              {:else}
                <svg viewBox="0 0 16 16"><path d="M8 7.5v4M8 4.8h.01" /></svg>
              {/if}
            </span>
            <div class="u072-tx">
              <b>{a.title}</b>
              <p>{a.message}</p>
              {#if typeof a.progress === 'number'}
                <div class="u072-prog" aria-hidden="true">
                  <i style:width="{Math.max(0, Math.min(100, a.progress))}%"></i>
                </div>
              {/if}
              {#if a.details}
                <button
                  class="u072-more"
                  type="button"
                  aria-expanded={expanded}
                  onclick={() => toggleDetails(a.id)}
                >
                  {expanded ? 'Hide' : 'Details'}
                  <svg viewBox="0 0 12 12" aria-hidden="true"><path d="M3 4.5l3 3 3-3" /></svg>
                </button>
                <div class="u072-log" class:on={expanded}>
                  <div><code>{a.details}</code></div>
                </div>
              {/if}
            </div>
            {#if a.dismissible !== false}
              <button
                class="u072-x"
                type="button"
                aria-label="Dismiss {a.title}"
                onclick={() => dismiss(a.id)}
              >
                <svg viewBox="0 0 13 13"><path d="M3 3l7 7M10 3l-7 7" /></svg>
              </button>
            {/if}
          </div>
        </div>
      </li>
    {/each}
  </ul>

  {#if allClear}
    <div class="u072-calm">
      <i><svg viewBox="0 0 26 26"><path d="M7 13.5l4 4L19 9" /></svg></i>
      <b>{emptyTitle}</b>
      <button class="u072-again" type="button" onclick={restoreAll}>
        {restoreLabel}
      </button>
    </div>
  {/if}
</div>

<style>
  :global(.u072) {
    position: relative;
    width: 100%;
    max-width: 100%;
    display: flex;
    flex-direction: column;
  }
  :global(.u072-head) {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    padding: 0 2px 10px;
  }
  :global(.u072-head b) {
    font-size: 15px;
    font-weight: 800;
    letter-spacing: -0.025em;
  }
  :global(.u072-head small) {
    font-size: 12px;
    font-weight: 700;
    color: var(--ux-ink-3);
  }
  :global(.u072-list) {
    margin: 0;
    padding: 0;
    list-style: none;
  }
  :global(.u072-it) {
    display: grid;
    grid-template-rows: 1fr;
    transition:
      grid-template-rows 0.45s var(--ux-ease) 0.12s,
      margin 0.45s var(--ux-ease) 0.12s;
    margin-bottom: 8px;
  }
  :global(.u072-it:last-child) {
    margin-bottom: 0;
  }
  :global(.u072-it > div) {
    min-height: 0;
    overflow: hidden;
  }
  :global(.u072-it.gone) {
    grid-template-rows: 0fr;
    margin-bottom: 0;
  }
  :global(.u072-a) {
    position: relative;
    display: flex;
    gap: 10px;
    padding: 12px 10px 12px 14px;
    border-radius: 14px;
    background: color-mix(in srgb, var(--c) 10%, var(--ux-surface));
    box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--c) 24%, transparent);
    transition:
      transform 0.4s var(--ux-ease),
      opacity 0.3s;
  }
  :global(.u072-a::before) {
    content: '';
    position: absolute;
    left: 0;
    top: 12px;
    bottom: 12px;
    width: 3px;
    border-radius: 0 3px 3px 0;
    background: var(--c);
  }
  :global(.u072-it.gone .u072-a) {
    transform: translateX(30px);
    opacity: 0;
  }
  :global(.u072-ic) {
    width: 26px;
    height: 26px;
    flex: none;
    border-radius: 8px;
    display: grid;
    place-items: center;
    background: var(--c);
    color: var(--ux-accent-ink);
  }
  :global(.u072-ic svg) {
    width: 15px;
    height: 15px;
    fill: none;
    stroke: currentColor;
    stroke-width: 2.4;
    stroke-linecap: round;
    stroke-linejoin: round;
  }
  :global(.u072-tx) {
    flex: 1;
    min-width: 0;
  }
  :global(.u072-tx b) {
    display: block;
    font-size: 13px;
    font-weight: 760;
    letter-spacing: -0.015em;
  }
  :global(.u072-tx p) {
    margin: 2px 0 0;
    font-size: 12px;
    line-height: 1.45;
    color: var(--ux-ink-2);
  }
  :global(.u072-more) {
    margin-top: 6px;
    border: 0;
    padding: 0;
    background: none;
    display: inline-flex;
    align-items: center;
    gap: 4px;
    font-size: 12px;
    font-weight: 720;
    color: var(--c);
  }
  :global(.u072-more svg) {
    width: 12px;
    height: 12px;
    fill: none;
    stroke: currentColor;
    stroke-width: 2.4;
    stroke-linecap: round;
    transition: transform 0.35s var(--ux-spring);
  }
  :global(.u072-more[aria-expanded='true'] svg) {
    transform: rotate(180deg);
  }
  :global(.u072-log) {
    display: grid;
    grid-template-rows: 0fr;
    transition: grid-template-rows 0.4s var(--ux-ease);
  }
  :global(.u072-log.on) {
    grid-template-rows: 1fr;
  }
  :global(.u072-log > div) {
    min-height: 0;
    overflow: hidden;
  }
  :global(.u072-log code) {
    display: block;
    margin-top: 8px;
    padding: 9px 10px;
    border-radius: 10px;
    background: var(--ux-surface-2);
    font: 600 11px/1.55 ui-monospace, SFMono-Regular, Menlo, monospace;
    color: var(--ux-ink-2);
    white-space: pre-wrap;
    word-break: break-word;
  }
  :global(.u072-prog) {
    height: 5px;
    margin-top: 8px;
    border-radius: 3px;
    background: color-mix(in srgb, var(--c) 18%, transparent);
    overflow: hidden;
  }
  :global(.u072-prog i) {
    display: block;
    height: 100%;
    border-radius: inherit;
    background: var(--c);
  }
  :global(.u072-x) {
    width: 26px;
    height: 26px;
    flex: none;
    border: 0;
    padding: 0;
    border-radius: 50%;
    display: grid;
    place-items: center;
    background: none;
    color: var(--ux-ink-3);
    transition:
      background-color 0.2s,
      color 0.2s,
      transform 0.3s var(--ux-spring);
  }
  :global(.u072-x:hover) {
    background: color-mix(in srgb, var(--c) 16%, transparent);
    color: var(--ux-ink);
  }
  :global(.u072-x:active) {
    transform: scale(0.85);
  }
  :global(.u072-x svg) {
    width: 12px;
    height: 12px;
    fill: none;
    stroke: currentColor;
    stroke-width: 2.4;
    stroke-linecap: round;
  }
  :global(.u072-calm) {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 8px;
    padding: 20px;
    text-align: center;
  }
  :global(.u072-calm i) {
    width: 44px;
    height: 44px;
    border-radius: 50%;
    display: grid;
    place-items: center;
    background: color-mix(in srgb, var(--ux-mint) 15%, transparent);
    color: var(--ux-mint);
  }
  :global(.u072-calm i svg) {
    width: 22px;
    height: 22px;
    fill: none;
    stroke: currentColor;
    stroke-width: 2.6;
    stroke-linecap: round;
    stroke-linejoin: round;
  }
  :global(.u072-calm b) {
    font-size: 13.5px;
    font-weight: 760;
  }
  :global(.u072-again) {
    height: 34px;
    padding: 0 14px;
    border: 0;
    border-radius: 999px;
    background: var(--ux-surface-2);
    font-size: 12px;
    font-weight: 700;
    color: var(--ux-ink);
  }
</style>
