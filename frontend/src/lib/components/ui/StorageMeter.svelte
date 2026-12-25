<!-- Lucian UX/UI Prompt #472 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#472 -->
<script lang="ts">
  import { onMount } from 'svelte';

  interface Props {
    title?: string;
    totalBytes?: number | null;
    usedBytes?: number | null;
    availableBytes?: number | null;
    moviesBytes?: number;
    seriesBytes?: number;
    compact?: boolean;
  }

  let {
    title = 'Storage',
    totalBytes = null,
    usedBytes = null,
    availableBytes = null,
    moviesBytes = 0,
    seriesBytes = 0,
    compact = false,
  }: Props = $props();

  const headingId = $props.id();

  type SegKey = 'm' | 's' | 'o' | 'f';

  interface Segment {
    key: SegKey;
    label: string;
    bytes: number;
    pct: number;
    color: string;
    isFree: boolean;
  }

  function formatStorageSize(bytes: number): string {
    const safe = Math.max(0, bytes);
    const tb = 1024 ** 4;
    const gb = 1024 ** 3;
    const mb = 1024 ** 2;
    if (safe >= tb) return `${(safe / tb).toFixed(safe >= 10 * tb ? 1 : 2)} TB`;
    if (safe >= gb) return `${(safe / gb).toFixed(1)} GB`;
    if (safe >= mb) return `${(safe / mb).toFixed(1)} MB`;
    if (safe > 0) return `${Math.round(safe / 1024)} KB`;
    return '0.0 GB';
  }

  function unitScale(bytes: number): { div: number; unit: string } {
    const tb = 1024 ** 4;
    const gb = 1024 ** 3;
    const mb = 1024 ** 2;
    if (bytes >= tb) return { div: tb, unit: 'TB' };
    if (bytes >= gb) return { div: gb, unit: 'GB' };
    return { div: mb, unit: 'MB' };
  }

  const hasDisk = $derived((totalBytes ?? 0) > 0);
  const safeMovies = $derived(Math.max(0, moviesBytes || 0));
  const safeSeries = $derived(Math.max(0, seriesBytes || 0));
  const mediaTotal = $derived(safeMovies + safeSeries);

  const capacityBytes = $derived(hasDisk ? (totalBytes ?? 0) : Math.max(1, mediaTotal));
  const effectiveUsedBytes = $derived.by(() => {
    if (!hasDisk) return mediaTotal;
    const derivedDiskUsed =
      usedBytes != null
        ? usedBytes
        : availableBytes != null
          ? Math.max(0, (totalBytes ?? 0) - availableBytes)
          : mediaTotal;
    return Math.min(capacityBytes, Math.max(mediaTotal, Math.max(0, derivedDiskUsed)));
  });

  const displayScale = $derived(unitScale(capacityBytes));
  const targetUsedValue = $derived(effectiveUsedBytes / displayScale.div);
  const totalFormatted = $derived(
    `${(capacityBytes / displayScale.div).toFixed(displayScale.unit === 'TB' ? 2 : 1)} ${displayScale.unit}`,
  );

  const segments = $derived.by<Segment[]>(() => {
    const cap = capacityBytes;
    const mBytes = Math.min(safeMovies, cap);
    const sBytes = Math.min(safeSeries, Math.max(0, cap - mBytes));

    const list: Segment[] = [
      {
        key: 'm',
        label: 'Movies',
        bytes: mBytes,
        pct: Math.round((mBytes / cap) * 100),
        color: 'var(--cui-gold)',
        isFree: false,
      },
      {
        key: 's',
        label: 'TV Series',
        bytes: sBytes,
        pct: Math.round((sBytes / cap) * 100),
        color: 'var(--ux-accent)',
        isFree: false,
      },
    ];

    if (hasDisk) {
      const otherBytes = Math.max(0, effectiveUsedBytes - mBytes - sBytes);
      const freeBytes = Math.max(0, cap - effectiveUsedBytes);
      list.push(
        {
          key: 'o',
          label: 'Other',
          bytes: otherBytes,
          pct: Math.round((otherBytes / cap) * 100),
          color: 'color-mix(in srgb, var(--ux-ink-3) 75%, var(--ux-surface-3))',
          isFree: false,
        },
        {
          key: 'f',
          label: 'Free',
          bytes: freeBytes,
          pct: Math.round((freeBytes / cap) * 100),
          color: 'color-mix(in srgb, var(--ux-ink) 12%, transparent)',
          isFree: true,
        },
      );
    }

    return list;
  });

  let root = $state<HTMLDivElement | null>(null);
  let legendEl = $state<HTMLUListElement | null>(null);
  let inView = $state(false);
  let activeIdx = $state(-1);
  let tickToggle = $state(false);
  let displayNum = $state('0.0');
  let rafId = 0;

  const activeSegment = $derived(activeIdx >= 0 ? (segments[activeIdx] ?? null) : null);

  function showSegment(idx: number) {
    if (idx === activeIdx) return;
    const was = activeIdx;
    activeIdx = idx;
    if (idx >= 0 && was >= 0) {
      tickToggle = !tickToggle;
    }
  }

  function animateCount(target: number) {
    cancelAnimationFrame(rafId);
    const reduced =
      typeof window !== 'undefined' &&
      typeof window.matchMedia === 'function' &&
      window.matchMedia('(prefers-reduced-motion: reduce)').matches;
    const decimals = displayScale.unit === 'TB' ? 2 : 1;
    if (reduced || !inView) {
      displayNum = target.toFixed(decimals);
      return;
    }
    const t0 = performance.now();
    const duration = 1250;
    displayNum = (0).toFixed(decimals);
    const step = (now: number) => {
      if (!root?.isConnected) return;
      const k = Math.min(1, Math.max(0, (now - t0 - 120) / duration));
      const eased = 1 - Math.pow(1 - k, 3);
      displayNum = (target * eased).toFixed(decimals);
      if (k < 1) {
        rafId = requestAnimationFrame(step);
      } else {
        rafId = 0;
      }
    };
    rafId = requestAnimationFrame(step);
  }

  $effect(() => {
    const val = targetUsedValue;
    if (inView) {
      animateCount(val);
    } else {
      displayNum = val.toFixed(displayScale.unit === 'TB' ? 2 : 1);
    }
  });

  onMount(() => {
    if (!root) return;
    const reduced =
      typeof window.matchMedia === 'function' &&
      window.matchMedia('(prefers-reduced-motion: reduce)').matches;
    if (reduced || typeof IntersectionObserver === 'undefined') {
      inView = true;
      return;
    }
    const io = new IntersectionObserver(
      (entries) => {
        if (entries.some((e) => e.isIntersecting)) {
          inView = true;
          io.disconnect();
        }
      },
      { threshold: 0.25 },
    );
    io.observe(root);
    return () => {
      io.disconnect();
      cancelAnimationFrame(rafId);
    };
  });
</script>

<div
  class="ux u472"
  class:is-in={inView}
  class:is-hl={activeIdx >= 0}
  class:is-compact={compact}
  bind:this={root}
>
  <section class="u472-c" aria-labelledby={headingId}>
    <div class="u472-hd">
      <h3 id={headingId}>{title}</h3>
      <div class="u472-sw">
        <p class="u472-us">
          <b class="u472-n">{displayNum}</b> {displayScale.unit} of {totalFormatted}
          {hasDisk ? 'used' : 'cataloged'}
        </p>
        {#key tickToggle}
          <p class="u472-si" class:is-tick={activeSegment !== null} aria-hidden="true">
            <i
              style:background={activeSegment?.isFree
                ? 'none'
                : (activeSegment?.color ?? 'transparent')}
              style:box-shadow={activeSegment?.isFree ? 'inset 0 0 0 1.5px currentColor' : undefined}
            ></i>
            <span class="u472-tl">{activeSegment?.label ?? ''}</span>
            <b class="u472-tv">{activeSegment ? formatStorageSize(activeSegment.bytes) : ''}</b>
            <em class="u472-tp">{activeSegment ? `· ${activeSegment.pct}%` : ''}</em>
          </p>
        {/key}
      </div>
    </div>

    <div
      class="u472-bar"
      role="progressbar"
      aria-label={`${title} used`}
      aria-valuemin={0}
      aria-valuemax={100}
      aria-valuenow={Math.round((effectiveUsedBytes / capacityBytes) * 100)}
      onpointerleave={() => {
        if (!legendEl?.contains(document.activeElement)) showSegment(-1);
      }}
    >
      {#each segments as seg, idx (seg.key)}
        {@const widthPct = seg.isFree ? 0 : Math.max(0, (seg.bytes / capacityBytes) * 100)}
        <span
          class="u472-s"
          class:is-on={activeIdx === idx}
          data-k={seg.key}
          style:--u472-i={idx}
          style:--u472-w={`${widthPct.toFixed(2)}%`}
          aria-hidden="true"
          onpointerenter={() => showSegment(idx)}
        ></span>
      {/each}
    </div>

    <ul class="u472-lg" bind:this={legendEl}>
      {#each segments as seg, idx (seg.key)}
        <li>
          <button
            type="button"
            class:u472-free={seg.isFree}
            class:is-on={activeIdx === idx}
            data-k={seg.key}
            onpointerenter={() => showSegment(idx)}
            onpointerleave={() => {
              if (document.activeElement !== document.querySelector(`[data-u472-btn="${headingId}-${seg.key}"]`)) {
                showSegment(-1);
              }
            }}
            onfocus={() => showSegment(idx)}
            onblur={() => showSegment(-1)}
            onclick={() => showSegment(activeIdx === idx ? -1 : idx)}
            data-u472-btn={`${headingId}-${seg.key}`}
          >
            <i></i>
            <span class="u472-nm">{seg.label}</span>
            <span class="u472-val">{formatStorageSize(seg.bytes)}</span>
            <span class="u472-sr"> ({seg.pct}%)</span>
          </button>
        </li>
      {/each}
    </ul>
  </section>
</div>

<style>
  .u472 {
    position: relative;
    width: 100%;
    min-width: 0;
  }

  .u472-c {
    position: relative;
    width: 100%;
    min-width: 0;
    padding: 14px 16px 12px;
    border-radius: 16px;
    background: var(--ux-surface-2);
    box-shadow:
      0 0 0 1px var(--ux-line),
      0 1px 2px var(--ux-shadow),
      0 16px 32px -24px var(--ux-shadow-strong);
  }

  .u472.is-compact .u472-c {
    padding: 10px 14px;
    border-radius: var(--cui-radius-card);
    background: var(--ux-surface);
    box-shadow: inset 0 0 0 1px var(--ux-line);
  }

  .u472-hd {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    justify-content: space-between;
    gap: 8px;
  }

  .u472-hd h3 {
    margin: 0;
    font-size: 13px;
    font-weight: 750;
    letter-spacing: -0.02em;
    color: var(--ux-ink);
  }

  .u472-sw {
    display: grid;
    justify-items: end;
    align-items: center;
    height: 18px;
    overflow: hidden;
    min-width: 0;
  }

  .u472-sw > p {
    grid-area: 1 / 1;
    display: flex;
    align-items: center;
    gap: 5px;
    margin: 0;
    font-size: 12px;
    color: var(--ux-ink-2);
    white-space: nowrap;
    font-variant-numeric: tabular-nums;
    transition:
      opacity 0.22s var(--ux-ease),
      transform 0.45s cubic-bezier(0.34, 1.5, 0.5, 1),
      filter 0.22s;
  }

  .u472-sw b {
    font-weight: 750;
    color: var(--ux-ink);
  }

  .u472-sw > .u472-us {
    display: block;
  }

  .u472-si {
    opacity: 0;
    transform: translateY(12px);
    filter: blur(2px);
  }

  .u472-si i {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    transition: background-color 0.2s;
    flex: none;
  }

  .u472-si em {
    font-style: normal;
    color: var(--ux-ink-3);
  }

  .u472.is-hl .u472-us {
    opacity: 0;
    transform: translateY(-12px);
    filter: blur(2px);
  }

  .u472.is-hl .u472-si {
    opacity: 1;
    transform: none;
    filter: none;
  }

  .u472-si.is-tick {
    animation: u472-tick 0.4s cubic-bezier(0.34, 1.6, 0.5, 1);
  }

  @keyframes u472-tick {
    from {
      transform: translateY(5px);
    }
  }

  .u472-bar {
    position: relative;
    display: flex;
    gap: 2px;
    height: 26px;
    margin: 8px 0 4px;
  }

  .u472-s {
    position: relative;
    flex: none;
    width: 0;
    height: 100%;
    min-width: 0;
    transition:
      width 0.95s cubic-bezier(0.22, 0.9, 0.24, 1),
      opacity 0.3s var(--ux-ease);
    transition-delay: calc(var(--u472-i) * 90ms + 120ms), 0s;
  }

  .u472.is-in .u472-s {
    width: var(--u472-w);
  }

  .u472-s[data-k='f'] {
    flex: 1;
    width: auto;
  }

  .u472-s::before {
    content: '';
    position: absolute;
    left: 0;
    right: 0;
    top: 50%;
    height: 12px;
    margin-top: -6px;
    border-radius: 3px;
    background: var(--u472-c);
    transition:
      height 0.5s cubic-bezier(0.34, 1.8, 0.5, 1),
      margin-top 0.5s cubic-bezier(0.34, 1.8, 0.5, 1),
      border-radius 0.3s,
      filter 0.3s;
  }

  .u472-s:first-child::before {
    border-radius: 6px 3px 3px 6px;
  }

  .u472-s:last-child::before {
    border-radius: 3px 6px 6px 3px;
  }

  .u472-s:only-child::before {
    border-radius: 6px;
  }

  .u472.is-hl .u472-s {
    opacity: 0.38;
  }

  .u472.is-hl .u472-s.is-on {
    opacity: 1;
  }

  .u472-s.is-on::before {
    height: 22px;
    margin-top: -11px;
    border-radius: 6px;
  }

  .u472-lg {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 2px 10px;
    margin: 0 -4px;
    padding: 0;
    list-style: none;
  }

  .u472-lg button {
    display: flex;
    align-items: center;
    gap: 5px;
    height: 26px;
    padding: 0 5px;
    border: 0;
    border-radius: 8px;
    background: none;
    font-size: 12px;
    font-weight: 550;
    color: var(--ux-ink-2);
    cursor: pointer;
    transition:
      background-color 0.2s,
      color 0.2s;
  }

  .u472-lg button:hover,
  .u472-lg button.is-on {
    background: var(--ux-surface-3);
    color: var(--ux-ink);
  }

  .u472 .u472-lg button:focus-visible {
    outline: 2px solid var(--ux-accent);
    outline-offset: 0;
  }

  .u472-lg i {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--u472-c);
    transition: transform 0.4s cubic-bezier(0.34, 1.8, 0.5, 1);
    flex: none;
  }

  .u472-lg button.is-on i {
    transform: scale(1.35);
  }

  .u472-val {
    font-family: var(--cui-font-mono);
    font-size: 11px;
    color: var(--ux-ink-3);
    font-variant-numeric: tabular-nums;
  }

  .u472-lg button.is-on .u472-val {
    color: var(--ux-ink-2);
  }

  .u472-lg .u472-free i {
    background: none;
    box-shadow: inset 0 0 0 1.5px var(--ux-ink-3);
  }

  .u472-sr {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
    white-space: nowrap;
  }

  .u472 [data-k='m'] {
    --u472-c: var(--cui-gold);
  }

  .u472 [data-k='s'] {
    --u472-c: var(--ux-accent);
  }

  .u472 [data-k='o'] {
    --u472-c: color-mix(in srgb, var(--ux-ink-3) 75%, var(--ux-surface-3));
  }

  .u472 [data-k='f'] {
    --u472-c: color-mix(in srgb, var(--ux-ink) 12%, transparent);
  }

  @media (prefers-reduced-motion: reduce) {
    .u472-s,
    .u472-s::before,
    .u472-sw > p,
    .u472-lg i {
      transition: none !important;
    }
    .u472-si.is-tick {
      animation: none !important;
    }
  }
</style>
