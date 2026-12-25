<!-- Lucian UX/UI Prompt #453 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#453 -->
<script lang="ts">
  import type { ActivityLogLine } from '../dubbingManagementHelpers';

  interface Props {
    title: string;
    summary: string;
    lines: ActivityLogLine[];
    running?: boolean;
    done?: boolean;
    error?: boolean;
    cached?: boolean;
    expanded?: boolean;
    onToggle?: () => void;
  }

  let {
    title,
    summary,
    lines,
    running = false,
    done = false,
    error = false,
    cached = false,
    expanded = false,
    onToggle,
  }: Props = $props();

  const uid = $props.id();
  const panelId = `${uid}-panel`;
  let headerBtnEl = $state<HTMLButtonElement | null>(null);

  function handleKeydown(event: KeyboardEvent) {
    if (event.key === 'Escape' && expanded) {
      event.preventDefault();
      event.stopPropagation();
      onToggle?.();
      headerBtnEl?.focus({ preventScroll: true });
    }
  }
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div
  class="ux u453"
  class:is-done={done}
  class:is-running={running}
  class:is-error={error}
  onkeydown={handleKeydown}
>
  <button
    type="button"
    class="u453-h"
    bind:this={headerBtnEl}
    aria-expanded={expanded ? 'true' : 'false'}
    aria-controls={panelId}
    onclick={() => onToggle?.()}
  >
    <span class="u453-ic" aria-hidden="true">
      <svg viewBox="0 0 24 24">
        <path
          d="M12 1.6c.8 5.3 5.1 9.6 10.4 10.4-5.3.8-9.6 5.1-10.4 10.4C11.2 17.1 6.9 12.8 1.6 12 6.9 11.2 11.2 6.9 12 1.6Z"
        />
      </svg>
    </span>

    <span class="u453-tx">
      {#if running}
        <span class="u453-a">{title}</span>
      {:else}
        <span class="u453-title">{title}</span>
      {/if}
    </span>

    <span class="u453-meta">
      {#if cached}
        <span class="u453-cached">Cached ✓</span>
      {/if}
      <span class="u453-summary">{summary}</span>
    </span>

    <svg class="u453-cv" viewBox="0 0 24 24" aria-hidden="true">
      <path d="m9.5 6 6 6-6 6" />
    </svg>
  </button>

  <div id={panelId} class="u453-pn" aria-hidden={!expanded}>
    <div class="u453-in">
      <div class="u453-ls">
        {#if lines.length === 0}
          <p class="u453-empty">
            {cached
              ? 'Reused from saved checkpoint on disk.'
              : 'No log events captured for this step yet.'}
          </p>
        {:else}
          {#each lines as line (line.id)}
            <p class="u453-ln is-on is-{line.tone}">
              <span class="u453-ln-ts">[{line.timeLabel}]</span>
              {#if line.progressPct != null}
                <span class="u453-ln-pct">{line.progressPct}%</span>
              {/if}
              <span class="u453-ln-msg">{line.message}</span>
            </p>
          {/each}
        {/if}
      </div>
    </div>
  </div>
</div>

<style>
  :global(.u453) {
    position: relative;
    width: 100%;
    border: 1px solid var(--ux-line);
    background: var(--ux-surface-0, var(--ux-page));
  }
  :global(.u453.is-running) {
    border-color: color-mix(in srgb, var(--ux-accent) 45%, var(--ux-line));
  }
  :global(.u453.is-error) {
    border-color: color-mix(in srgb, var(--ux-danger) 45%, var(--ux-line));
  }
  :global(.u453-h) {
    width: 100%;
    display: flex;
    align-items: center;
    gap: 8px;
    min-height: 36px;
    padding: 4px 10px;
    border: 0;
    background: none;
    font-size: 12.5px;
    font-weight: 600;
    letter-spacing: -0.01em;
    color: var(--ux-ink-2);
    text-align: left;
    transition: background-color 0.2s var(--ux-ease), color 0.2s var(--ux-ease);
  }
  :global(.u453-h:hover) {
    background: color-mix(in srgb, var(--ux-ink) 5%, transparent);
    color: var(--ux-ink);
  }
  :global(.u453-h:focus-visible) {
    outline: 2px solid var(--ux-accent);
    outline-offset: -2px;
  }
  :global(.u453-ic) {
    flex: none;
    width: 15px;
    height: 15px;
    color: var(--ux-ink-3);
    transition: color 0.4s var(--ux-ease);
  }
  :global(.u453.is-running .u453-ic) {
    color: var(--ux-accent);
  }
  :global(.u453.is-error .u453-ic) {
    color: var(--ux-danger);
  }
  :global(.u453.is-done .u453-ic) {
    color: var(--ux-mint);
  }
  :global(.u453-ic svg) {
    display: block;
    width: 15px;
    height: 15px;
    fill: currentColor;
  }
  :global(.u453.is-running .u453-ic svg) {
    animation: u453-spin 2.4s linear infinite;
  }
  @keyframes u453-spin {
    0% {
      transform: rotate(0deg) scale(1);
    }
    50% {
      transform: rotate(180deg) scale(0.8);
    }
    100% {
      transform: rotate(360deg) scale(1);
    }
  }
  :global(.u453-tx) {
    flex: 1;
    min-width: 0;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  :global(.u453-title) {
    color: var(--ux-ink);
  }
  :global(.u453.is-error .u453-title) {
    color: var(--ux-danger);
  }
  :global(.u453-a) {
    color: var(--ux-ink-3);
    background: linear-gradient(
      100deg,
      var(--ux-ink-3) 0 36%,
      var(--ux-ink) 50%,
      var(--ux-ink-3) 64% 100%
    );
    background-size: 280% 100%;
    background-position: 100% 0;
    -webkit-background-clip: text;
    background-clip: text;
    -webkit-text-fill-color: transparent;
    animation: u453-sh 1.9s cubic-bezier(0.45, 0, 0.55, 1) infinite;
  }
  @keyframes u453-sh {
    to {
      background-position: 0 0;
    }
  }
  :global(.u453-meta) {
    flex: none;
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }
  :global(.u453-cached) {
    display: inline-flex;
    align-items: center;
    height: 17px;
    padding: 0 5px;
    border: 1px solid color-mix(in srgb, var(--ux-mint) 38%, transparent);
    background: color-mix(in srgb, var(--ux-mint) 14%, transparent);
    color: var(--ux-mint);
    font-size: 10px;
    font-weight: 700;
  }
  :global(.u453-summary) {
    font-family: var(--cui-font-mono, ui-monospace, SFMono-Regular, Menlo, monospace);
    font-size: 10.5px;
    color: var(--ux-ink-3);
    white-space: nowrap;
  }
  :global(.u453-cv) {
    flex: none;
    width: 14px;
    height: 14px;
    fill: none;
    stroke: currentColor;
    stroke-width: 2;
    stroke-linecap: round;
    stroke-linejoin: round;
    opacity: 0.75;
    transition: transform 0.35s cubic-bezier(0.3, 1.5, 0.5, 1);
  }
  :global(.u453-h[aria-expanded='true'] .u453-cv) {
    transform: rotate(90deg);
  }
  :global(.u453-pn) {
    display: grid;
    grid-template-rows: 0fr;
    transition: grid-template-rows 0.32s cubic-bezier(0.3, 0.9, 0.3, 1);
  }
  :global(.u453-h[aria-expanded='true'] + .u453-pn) {
    grid-template-rows: 1fr;
  }
  :global(.u453-in) {
    min-height: 0;
    overflow: hidden;
  }
  :global(.u453-ls) {
    margin: 0 10px 8px 17px;
    padding: 4px 0 2px 12px;
    border-left: 1.5px solid var(--ux-line-2);
    display: flex;
    flex-direction: column;
    gap: 3px;
    font-family: var(--cui-font-mono, ui-monospace, SFMono-Regular, Menlo, monospace);
    font-size: 11px;
    line-height: 1.45;
  }
  :global(.u453-empty) {
    margin: 0;
    padding: 2px 0;
    color: var(--ux-ink-3);
    font-style: italic;
  }
  :global(.u453-ln) {
    margin: 0;
    display: flex;
    align-items: baseline;
    gap: 7px;
    padding: 1px 0;
    color: var(--ux-ink-2);
  }
  :global(.u453-ln.is-danger) {
    color: var(--ux-danger);
  }
  :global(.u453-ln.is-warning) {
    color: var(--ux-warn);
  }
  :global(.u453-ln.is-success) {
    color: var(--ux-mint);
  }
  :global(.u453-ln-ts) {
    flex: none;
    color: var(--ux-ink-3);
  }
  :global(.u453-ln-pct) {
    flex: none;
    color: var(--ux-accent);
    min-width: 2.4rem;
    text-align: right;
  }
  :global(.u453-ln-msg) {
    min-width: 0;
    word-break: break-word;
    color: inherit;
  }
  @media (prefers-reduced-motion: reduce) {
    :global(.u453-ic svg),
    :global(.u453-a),
    :global(.u453-pn),
    :global(.u453-cv) {
      animation: none !important;
      transition: none !important;
    }
    :global(.u453-a) {
      -webkit-text-fill-color: var(--ux-ink);
      color: var(--ux-ink);
    }
  }
</style>
