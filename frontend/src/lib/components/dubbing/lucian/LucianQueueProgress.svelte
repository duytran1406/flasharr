<!-- Lucian UX/UI Prompt #083 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#083 -->
<script lang="ts">
  import { onMount } from 'svelte';

  export interface LucianQueueLogLine {
    id: string;
    time?: string;
    text: string;
    done?: boolean;
  }

  interface Props {
    title: string;
    subtitle?: string;
    status?: 'queued' | 'running' | 'done' | 'held' | 'failed';
    statusLabel?: string;
    progress?: number | null;
    metaLeft?: string;
    metaRight?: string;
    logs?: LucianQueueLogLine[];
  }

  let {
    title,
    subtitle = '',
    status = 'queued',
    statusLabel,
    progress = null,
    metaLeft = '',
    metaRight = '',
    logs = [],
  }: Props = $props();

  let root: HTMLDivElement | undefined = $state();
  let isDet = $derived(typeof progress === 'number' && status !== 'queued');
  let isDone = $derived(status === 'done');
  let pct = $derived(
    typeof progress === 'number' ? Math.max(0, Math.min(1, progress > 1 ? progress / 100 : progress)) : 0
  );
  let pillColor = $derived(
    status === 'done'
      ? 'var(--ux-mint)'
      : status === 'running'
        ? 'var(--ux-accent)'
        : status === 'failed'
          ? 'var(--ux-danger)'
          : 'var(--ux-warn)'
  );
  let pillText = $derived(
    statusLabel ??
      (status === 'done'
        ? 'Done'
        : status === 'running'
          ? 'Running'
          : status === 'held'
            ? 'Held'
            : status === 'failed'
              ? 'Failed'
              : 'Queued')
  );

  onMount(() => {
    return () => {};
  });
</script>

<div bind:this={root} class="ux u083" class:is-det={isDet} class:is-done={isDone}>
  <div class="u083-h">
    <span class="u083-title">
      <b>{title}</b>
      {#if subtitle}<small>{subtitle}</small>{/if}
    </span>
    <span class="u083-pill" role="status" aria-live="polite" style:--c={pillColor}>
      {pillText}
    </span>
  </div>

  <div
    class="u083-trk"
    role="progressbar"
    aria-label={title}
    aria-valuemin="0"
    aria-valuemax="100"
    aria-valuenow={isDet ? Math.round(pct * 100) : undefined}
  >
    <span class="u083-seg a" aria-hidden="true"></span>
    <span class="u083-seg b" aria-hidden="true"></span>
    <span class="u083-fill" style:--p={pct.toFixed(4)} aria-hidden="true"></span>
  </div>

  {#if metaLeft || metaRight}
    <div class="u083-meta">
      <span class="u083-l">{metaLeft}</span>
      <span class="u083-r">{metaRight}</span>
    </div>
  {/if}

  {#if logs.length > 0}
    <ol class="u083-log" aria-label="Progress log">
      {#each logs as line (line.id)}
        <li class:ok={line.done}>
          <span class="u083-st" aria-hidden="true"></span>
          {#if line.time}<time>{line.time}</time>{/if}
          <span>{line.text}</span>
        </li>
      {/each}
    </ol>
  {/if}
</div>

<style>
  :global(.u083) {
    position: relative;
    width: 100%;
    max-width: 100%;
    display: flex;
    flex-direction: column;
    padding: 16px;
    border-radius: 20px;
    background: var(--ux-surface);
    box-shadow:
      0 0 0 1px var(--ux-line),
      0 20px 44px -28px var(--ux-shadow-strong);
    overflow: hidden;
  }
  :global(.u083-h) {
    display: flex;
    align-items: center;
    gap: 10px;
  }
  :global(.u083-title) {
    min-width: 0;
  }
  :global(.u083-h b) {
    display: block;
    font-size: 14.5px;
    font-weight: 800;
    letter-spacing: -0.025em;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  :global(.u083-h small) {
    display: block;
    font-size: 11.5px;
    font-weight: 600;
    color: var(--ux-ink-3);
  }
  :global(.u083-pill) {
    margin-left: auto;
    flex: none;
    height: 24px;
    padding: 0 10px;
    border-radius: 999px;
    display: inline-flex;
    align-items: center;
    gap: 6px;
    background: color-mix(in srgb, var(--c) 14%, transparent);
    color: var(--c);
    font-size: 11.5px;
    font-weight: 780;
    transition:
      background-color 0.4s,
      color 0.4s;
  }
  :global(.u083-pill::before) {
    content: '';
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: currentColor;
    animation: u083-blink 1.2s ease-in-out infinite;
  }
  :global(.u083.is-done .u083-pill::before) {
    animation: none;
  }
  @keyframes u083-blink {
    50% {
      opacity: 0.3;
    }
  }
  :global(.u083-trk) {
    position: relative;
    height: 6px;
    margin: 14px 0 6px;
    border-radius: 3px;
    background: var(--ux-surface-3);
    overflow: hidden;
  }
  :global(.u083-seg) {
    position: absolute;
    top: 0;
    bottom: 0;
    border-radius: inherit;
    background: var(--ux-accent);
    transition: opacity 0.4s;
  }
  :global(.u083-seg.a) {
    animation: u083-a 1.6s cubic-bezier(0.65, 0.05, 0.35, 1) infinite;
  }
  :global(.u083-seg.b) {
    animation: u083-b 1.6s cubic-bezier(0.25, 0.6, 0.4, 1) 0.55s infinite;
  }
  @keyframes u083-a {
    0% {
      left: -35%;
      right: 100%;
    }
    60% {
      left: 100%;
      right: -90%;
    }
    100% {
      left: 100%;
      right: -90%;
    }
  }
  @keyframes u083-b {
    0% {
      left: -200%;
      right: 100%;
    }
    60% {
      left: 107%;
      right: -8%;
    }
    100% {
      left: 107%;
      right: -8%;
    }
  }
  :global(.u083-fill) {
    position: absolute;
    left: 0;
    top: 0;
    bottom: 0;
    width: 100%;
    border-radius: inherit;
    background: var(--ux-accent);
    transform-origin: 0 50%;
    transform: scaleX(var(--p, 0));
    opacity: 0;
    transition:
      transform 0.5s var(--ux-ease),
      opacity 0.3s,
      background-color 0.4s;
  }
  :global(.u083.is-det .u083-seg) {
    opacity: 0;
  }
  :global(.u083.is-det .u083-fill) {
    opacity: 1;
  }
  :global(.u083.is-done .u083-fill) {
    background: var(--ux-mint);
  }
  :global(.u083-meta) {
    display: flex;
    justify-content: space-between;
    gap: 8px;
    font-size: 11.5px;
    font-weight: 680;
    color: var(--ux-ink-3);
    font-variant-numeric: tabular-nums;
  }
  :global(.u083-log) {
    margin: 12px 0 0;
    padding: 10px 12px;
    border-radius: 14px;
    background: var(--ux-surface-2);
    list-style: none;
    display: flex;
    flex-direction: column;
    gap: 6px;
    font-size: 12px;
    font-weight: 600;
    line-height: 1.4;
    max-height: 180px;
    overflow-y: auto;
  }
  :global(.u083-log li) {
    display: flex;
    align-items: center;
    gap: 8px;
    color: var(--ux-ink-2);
    animation: u083-in 0.35s var(--ux-ease);
  }
  @keyframes u083-in {
    from {
      opacity: 0;
      transform: translateY(6px);
    }
  }
  :global(.u083-log time) {
    color: var(--ux-ink-3);
    font: 600 11px ui-monospace, SFMono-Regular, Menlo, monospace;
    flex: none;
  }
  :global(.u083-st) {
    width: 14px;
    height: 14px;
    flex: none;
    position: relative;
  }
  :global(.u083-st::before) {
    content: '';
    position: absolute;
    inset: 0;
    border-radius: 50%;
    border: 2px solid var(--ux-accent);
    border-right-color: transparent;
    animation: u083-spin 0.7s linear infinite;
  }
  :global(.u083-log li.ok .u083-st::before) {
    border: 0;
    animation: none;
    background: var(--ux-mint);
    -webkit-mask: url("data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 14 14'%3E%3Cpath d='M3 7.4l2.6 2.6L11 4.6' fill='none' stroke='%23000' stroke-width='2.4' stroke-linecap='round' stroke-linejoin='round'/%3E%3C/svg%3E")
      center/100% no-repeat;
    mask: url("data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 14 14'%3E%3Cpath d='M3 7.4l2.6 2.6L11 4.6' fill='none' stroke='%23000' stroke-width='2.4' stroke-linecap='round' stroke-linejoin='round'/%3E%3C/svg%3E")
      center/100% no-repeat;
  }
  :global(.u083-log li.ok) {
    color: var(--ux-ink-3);
  }
  @keyframes u083-spin {
    to {
      transform: rotate(360deg);
    }
  }
</style>
