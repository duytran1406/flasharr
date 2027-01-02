<!-- Lucian UX/UI Prompt #426 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#426 -->
<script lang="ts">
  import { onMount } from 'svelte';
  import { Cpu, Layers, Sparkles, Wallet } from 'lucide-svelte';
  import { Badge } from '@media-set/core-ui';
  import type { DubbingHealthResponse } from '$lib/api/dubbing';
  import { extractTelemetry, formatCredits } from './dubbingManagementHelpers';

  interface Props {
    health: DubbingHealthResponse | null;
    onOpenSettings?: () => void;
  }

  let { health, onOpenSettings }: Props = $props();
  const t = $derived(extractTelemetry(health));

  const DIGITS_20 = '01234567890123456789'.split('');

  const gpuFreeLabel = $derived(
    t.gpuFreeMb != null ? Math.round(t.gpuFreeMb).toLocaleString('en-US') : '—',
  );
  const gpuUsedPct = $derived(
    t.gpuUsedMb != null && t.gpuTotalMb != null && t.gpuTotalMb > 0
      ? Math.max(0, Math.min(100, Math.round((t.gpuUsedMb / t.gpuTotalMb) * 100)))
      : null,
  );
  const gpuPrimaryLabel = $derived(
    t.gpuUsedMb != null && t.gpuTotalMb != null && t.gpuTotalMb > 0
      ? `${(t.gpuUsedMb / 1024).toFixed(1)} / ${(t.gpuTotalMb / 1024).toFixed(1)}`
      : t.gpuFreeMb != null
        ? gpuFreeLabel
        : '—',
  );
  const gpuPrimaryUnit = $derived(
    t.gpuUsedMb != null && t.gpuTotalMb != null && t.gpuTotalMb > 0
      ? 'GiB used'
      : t.gpuFreeMb != null
        ? 'MiB free'
        : '',
  );
  const gpuBarTone = $derived<'normal' | 'hi' | 'max'>(
    gpuUsedPct != null && gpuUsedPct >= 92
      ? 'max'
      : gpuUsedPct != null && gpuUsedPct >= 80
        ? 'hi'
        : 'normal',
  );
  const activeLanesCount = $derived((t.gpuLaneJobId ? 1 : 0) + (t.ioLaneJobId ? 1 : 0));
  const creditsLabel = $derived(formatCredits(t.monthlyCredits));
  const governorZoneTone = $derived<'success' | 'warning' | 'danger' | 'neutral'>(
    t.governor?.zone === 'RED'
      ? 'danger'
      : t.governor?.zone === 'ORANGE' || t.governor?.zone === 'YELLOW'
        ? 'warning'
        : t.governor
          ? 'success'
          : 'neutral',
  );
  const totalPoolActive = $derived(
    t.pools.reduce((sum, p) => sum + p.reservedUnits, 0),
  );
  const totalPoolCapacity = $derived(
    t.pools.reduce((sum, p) => sum + p.dynamicMaxUnits, 0),
  );
  const throttledPoolCount = $derived(t.pools.filter((p) => p.throttled).length);

  function fmtMb(val: number | null | undefined): string {
    if (val == null || !Number.isFinite(val)) return '—';
    return val >= 1024 ? `${(val / 1024).toFixed(1)} GiB` : `${Math.round(val)} MiB`;
  }

  function parseParts(value: string): Array<{ isDigit: boolean; ch: string; k: number }> {
    let k = 0;
    return value.split('').map((ch) => {
      if (/\d/.test(ch)) {
        const part = { isDigit: true, ch, k };
        k += 1;
        return part;
      }
      return { isDigit: false, ch, k: 0 };
    });
  }

  let root = $state<HTMLElement | null>(null);
  let shown = $state(true);
  let cellEls = $state<Array<HTMLElement | null>>([null, null, null, null]);
  const lastRoll = [0, 0, 0, 0];

  function isReducedMotion(): boolean {
    if (typeof window === 'undefined' || typeof window.matchMedia !== 'function') return false;
    return window.matchMedia('(prefers-reduced-motion: reduce)').matches;
  }

  function rollCell(idx: number) {
    if (!shown || isReducedMotion()) return;
    const now = Date.now();
    if (now - lastRoll[idx] < 900) return;
    lastRoll[idx] = now;
    const cell = cellEls[idx];
    if (!cell) return;
    const tracks = cell.querySelectorAll<HTMLElement>('.u426-col > span');
    tracks.forEach((track) => {
      const target = Number(track.dataset.d ?? 0);
      track.style.transition = 'none';
      track.style.setProperty('--d', String(target));
    });
    void cell.offsetWidth;
    tracks.forEach((track) => {
      const target = Number(track.dataset.d ?? 0);
      track.style.transition = '';
      track.style.setProperty('--d', String(target + 10));
    });
  }

  onMount(() => {
    if (!root) return;
    if (isReducedMotion() || typeof IntersectionObserver === 'undefined') {
      shown = true;
      return;
    }
    const io = new IntersectionObserver(
      (entries) => {
        if (entries.some((entry) => entry.isIntersecting)) {
          shown = true;
          io.disconnect();
        }
      },
      { threshold: 0.2 },
    );
    io.observe(root);
    return () => io.disconnect();
  });
</script>

<section class="ux u426 tel-grid" aria-label="Dubarr telemetry" bind:this={root}>
  <ul class="u426-cd bento-card">
    <li>
      <div
        bind:this={cellEls[0]}
        class="u426-c"
        role="group"
        aria-label={`Compute / GPU: ${gpuPrimaryLabel}${gpuPrimaryUnit ? ' ' + gpuPrimaryUnit : ''} on ${t.gpuName}`}
        onpointerenter={() => rollCell(0)}
      >
        <div class="u426-eyebrow eyebrow-split">
          <span class="eyebrow-left">
            <Cpu size={13} aria-hidden="true" />
            <span>Compute / GPU</span>
          </span>
          <Badge tone={gpuBarTone === 'max' ? 'danger' : gpuBarTone === 'hi' ? 'warning' : 'info'} size="xs" mono>
            {gpuUsedPct != null ? `${t.computeDevice} · ${gpuUsedPct}%` : t.computeDevice}
          </Badge>
        </div>
        <div class="u426-primary-row">
          <span class="u426-n" aria-hidden="true">
            {#each parseParts(gpuPrimaryLabel) as part, idx (idx)}
              {#if part.isDigit}
                {@const d = Number(part.ch)}
                <span class="u426-col">
                  <span data-d={d} style:--k={part.k} style:--d={shown ? d + 10 : 0}>
                    {#each DIGITS_20 as digit, di (di)}<b>{digit}</b>{/each}
                  </span>
                </span>
              {:else}
                <i>{part.ch}</i>
              {/if}
            {/each}
          </span>
          {#if gpuPrimaryUnit}
            <span class="u426-unit">{gpuPrimaryUnit}</span>
          {/if}
        </div>
        <small class="u426-sec" title={t.gpuName}>
          {t.gpuName}
          {#if t.gpuFreeMb != null}
            · {gpuFreeLabel} MiB free
          {:else}
            · Memory usage unavailable
          {/if}
        </small>
        <span class="u426-track" aria-hidden="true">
          <span
            class="u426-fill"
            class:is-hi={gpuBarTone === 'hi'}
            class:is-max={gpuBarTone === 'max'}
            style:width={`${gpuUsedPct ?? 0}%`}
          ></span>
        </span>
      </div>
    </li>

    <li>
      {#if onOpenSettings}
        <button
          bind:this={cellEls[1]}
          type="button"
          class="u426-c u426-btn"
          onclick={onOpenSettings}
          aria-label="Open Dubarr runtime settings for TTS provider"
        >
          <div class="u426-eyebrow eyebrow-split">
            <span class="eyebrow-left">
              <Sparkles size={12} aria-hidden="true" />
              <span>TTS Provider (BYOK)</span>
            </span>
            <Badge tone={t.ttsConfigured ? 'success' : 'warning'} size="xs">
              {t.ttsConfigured ? 'Configured' : 'Needs API Key'}
            </Badge>
          </div>
          <div class="u426-title-val" title={t.ttsProviderLabel}>{t.ttsProviderLabel}</div>
          <small class="u426-sec" title={`Model: ${t.defaultModel} · Click to configure`}>
            Model: {t.defaultModel} · Click to configure
          </small>
        </button>
      {:else}
        <div
          bind:this={cellEls[1]}
          class="u426-c"
          role="group"
          aria-label={`TTS Provider: ${t.ttsProviderLabel}`}
        >
          <div class="u426-eyebrow eyebrow-split">
            <span class="eyebrow-left">
              <Sparkles size={12} aria-hidden="true" />
              <span>TTS Provider (BYOK)</span>
            </span>
            <Badge tone={t.ttsConfigured ? 'success' : 'warning'} size="xs">
              {t.ttsConfigured ? 'Configured' : 'Needs API Key'}
            </Badge>
          </div>
          <div class="u426-title-val" title={t.ttsProviderLabel}>{t.ttsProviderLabel}</div>
          <small class="u426-sec" title={`Model: ${t.defaultModel}`}>
            Model: {t.defaultModel}
          </small>
        </div>
      {/if}
    </li>

    <li>
      <div
        bind:this={cellEls[2]}
        class="u426-c"
        role="group"
        aria-label={`Worker Lanes: ${activeLanesCount} of 2 active`}
        onpointerenter={() => rollCell(2)}
      >
        <div class="u426-eyebrow eyebrow-split">
          <span class="eyebrow-left">
            <Layers size={12} aria-hidden="true" />
            <span>Worker Lanes</span>
          </span>
          <Badge tone={activeLanesCount > 0 ? 'primary' : 'neutral'} size="xs">
            {activeLanesCount > 0 ? 'Busy' : 'Idle'}
          </Badge>
        </div>
        <div class="u426-primary-row">
          <span class="u426-n" aria-hidden="true">
            {#each parseParts(String(activeLanesCount)) as part, idx (idx)}
              {#if part.isDigit}
                {@const d = Number(part.ch)}
                <span class="u426-col">
                  <span data-d={d} style:--k={part.k} style:--d={shown ? d + 10 : 0}>
                    {#each DIGITS_20 as digit, di (di)}<b>{digit}</b>{/each}
                  </span>
                </span>
              {:else}
                <i>{part.ch}</i>
              {/if}
            {/each}
          </span>
          <span class="u426-unit">/ 2 active</span>
        </div>
        <div class="u426-subgrid">
          <div class="u426-subitem" data-tone={t.gpuLaneJobId ? 'primary' : 'muted'}>
            <span class="u426-subdot" aria-hidden="true"></span>
            <span class="u426-sublabel">GPU</span>
            <span class="u426-subval" title={t.gpuLaneJobId ?? 'Idle'}>
              {t.gpuLaneJobId ?? 'Idle'}
            </span>
          </div>
          <div class="u426-subitem" data-tone={t.ioLaneJobId ? 'primary' : 'muted'}>
            <span class="u426-subdot" aria-hidden="true"></span>
            <span class="u426-sublabel">I/O</span>
            <span class="u426-subval" title={t.ioLaneJobId ?? 'Idle'}>
              {t.ioLaneJobId ?? 'Idle'}
            </span>
          </div>
        </div>
      </div>
    </li>

    <li>
      <div
        bind:this={cellEls[3]}
        class="u426-c"
        role="group"
        aria-label={`Monthly Usage: ${creditsLabel} credits`}
        onpointerenter={() => rollCell(3)}
      >
        <div class="u426-eyebrow">
          <Wallet size={12} aria-hidden="true" />
          <span>Monthly Usage</span>
        </div>
        <div class="u426-primary-row">
          <span class="u426-n" aria-hidden="true">
            {#each parseParts(creditsLabel) as part, idx (idx)}
              {#if part.isDigit}
                {@const d = Number(part.ch)}
                <span class="u426-col">
                  <span data-d={d} style:--k={part.k} style:--d={shown ? d + 10 : 0}>
                    {#each DIGITS_20 as digit, di (di)}<b>{digit}</b>{/each}
                  </span>
                </span>
              {:else}
                <i>{part.ch}</i>
              {/if}
            {/each}
          </span>
          <span class="u426-unit">credits</span>
        </div>
        <div class="u426-subgrid">
          <div class="u426-subitem" data-tone={t.publisherReady ? 'success' : 'muted'}>
            <span class="u426-subdot" aria-hidden="true"></span>
            <span class="u426-sublabel">Auto-publish</span>
            <span class="u426-subval">{t.publisherReady ? 'Ready' : 'Off'}</span>
          </div>
          <div class="u426-subitem" data-tone={t.jellyfinReachable ? 'success' : 'warning'}>
            <span class="u426-subdot" aria-hidden="true"></span>
            <span class="u426-sublabel">Jellyfin</span>
            <span class="u426-subval">{t.jellyfinReachable ? 'Online' : 'Offline'}</span>
          </div>
        </div>
      </div>
    </li>
  </ul>

  {#if t.pools.length > 0 || t.governor || t.wipLedger}
    <div class="v63-telemetry-bar" role="region" aria-label="5-pool phase scheduler and resource governor">
      {#if t.pools.length > 0}
        <div class="v63-pools" role="list" aria-label="Worker pool utilization">
          {#each t.pools as pool (pool.name)}
            <div
              class="v63-pool-pill"
              class:is-busy={pool.reservedUnits > 0}
              class:is-throttled={pool.throttled}
              role="listitem"
              title={`${pool.label}: ${pool.reservedUnits}/${pool.dynamicMaxUnits} units (base ${pool.baseMaxUnits})${pool.vipWaiters > 0 ? ` · ${pool.vipWaiters} VIP waiting` : ''}${pool.throttled ? ' · dynamically throttled' : ''}`}
            >
              <span class="v63-pool-dot" aria-hidden="true"></span>
              <span class="v63-pool-name">{pool.label}</span>
              <span class="v63-pool-units">{pool.reservedUnits}/{pool.dynamicMaxUnits}</span>
              {#if pool.throttled}
                <span class="v63-pool-flag is-warn">↓{pool.baseMaxUnits}</span>
              {/if}
              {#if pool.vipWaiters > 0}
                <span class="v63-pool-flag is-vip">VIP {pool.vipWaiters}</span>
              {/if}
            </div>
          {/each}
        </div>
      {/if}

      {#if t.governor || t.wipLedger}
        <div class="v63-governor">
          {#if t.governor}
            <span class="v63-gov-zone" data-zone={t.governor.zone}>
              <Badge tone={governorZoneTone} size="xs" dot mono>{t.governor.zone}</Badge>
            </span>
            <span class="v63-gov-metric" title="Active non-reclaimable RAM vs OS file cache">
              <span class="v63-gov-k">RAM</span>
              <b>{fmtMb(t.governor.activeNonreclaimableMb)}</b>
              <span class="v63-gov-sub">/ cache {fmtMb(t.governor.fileCacheMb)}</span>
            </span>
            <span class="v63-gov-metric" title="Free GPU VRAM reported by governor">
              <span class="v63-gov-k">VRAM</span>
              <b>{fmtMb(t.governor.vramFreeMb)}</b>
            </span>
            <span class="v63-gov-metric" title="CPU pressure stall (10s average)">
              <span class="v63-gov-k">CPU pressure</span>
              <b>{t.governor.cpuSomeAvg10 != null ? `${t.governor.cpuSomeAvg10.toFixed(1)}%` : '—'}</b>
            </span>
          {/if}
          {#if t.wipLedger}
            <span class="v63-gov-metric" title="Active work-in-progress jobs and audio mixing leases">
              <span class="v63-gov-k">WIP</span>
              <b>{t.wipLedger.wipJobs}</b>
              {#if t.wipLedger.activeMixJobs > 0}
                <span class="v63-gov-sub">({t.wipLedger.activeMixJobs} mixing)</span>
              {/if}
            </span>
          {/if}
          {#if t.pools.length > 0}
            <span class="v63-gov-metric" title="Reserved slots across worker pools">
              <span class="v63-gov-k">Slots</span>
              <b>{totalPoolActive}/{totalPoolCapacity}</b>
              {#if throttledPoolCount > 0}
                <span class="v63-gov-warn">({throttledPoolCount} throttled)</span>
              {/if}
            </span>
          {/if}
        </div>
      {/if}
    </div>
  {/if}
</section>

<style>
  .u426 {
    position: relative;
    flex: none;
    width: 100%;
    min-width: 0;
  }

  .u426-cd {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    width: 100%;
    margin: 0;
    padding: 0;
    list-style: none;
    border-radius: var(--cui-radius-card);
  }

  .u426-cd > li {
    position: relative;
    min-width: 0;
    display: flex;
  }

  .u426-cd > li:nth-child(even)::before {
    content: '';
    position: absolute;
    left: 0;
    top: 16px;
    bottom: 16px;
    width: 1px;
    background: var(--cui-glass-border);
    pointer-events: none;
  }

  .u426-cd > li:nth-child(n + 3)::after {
    content: '';
    position: absolute;
    left: 18px;
    right: 18px;
    top: 0;
    height: 1px;
    background: var(--cui-glass-border);
    pointer-events: none;
  }

  .u426-c {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    justify-content: center;
    gap: 8px;
    width: 100%;
    min-width: 0;
    min-height: 122px;
    padding: 20px 24px;
    color: var(--cui-text-primary);
    text-align: left;
  }

  .u426-btn {
    background: transparent;
    border: 0;
    font: inherit;
    cursor: pointer;
    transition: background-color 0.2s var(--cui-ease-out);
  }

  .u426-btn:focus-visible {
    outline: 2px solid var(--cui-primary);
    outline-offset: -3px;
  }

  @media (hover: hover) and (pointer: fine) {
    .u426-btn:hover {
      background: var(--cui-surface-hover);
    }
  }

  .u426-eyebrow {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    width: 100%;
    min-width: 0;
    font-size: 0.78rem;
    font-weight: 600;
    color: var(--cui-text-secondary);
    white-space: nowrap;
  }

  .u426-eyebrow :global(svg) {
    color: var(--cui-primary);
    opacity: 0.9;
    flex: none;
  }

  .eyebrow-split {
    justify-content: space-between;
  }

  .eyebrow-left {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
    overflow: hidden;
  }

  .eyebrow-left span {
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .u426-primary-row {
    display: flex;
    align-items: baseline;
    gap: 6px;
    min-width: 0;
    max-width: 100%;
  }

  .u426-n {
    display: flex;
    align-items: center;
    height: 26px;
    font-family: var(--cui-font-mono);
    font-size: 1.25rem;
    line-height: 26px;
    font-weight: 800;
    letter-spacing: -0.02em;
    font-variant-numeric: tabular-nums;
    color: var(--cui-text-primary);
  }

  .u426-unit {
    font-size: var(--cui-text-xs);
    font-weight: 500;
    color: var(--cui-text-tertiary);
    white-space: nowrap;
  }

  .u426-n i {
    font-style: normal;
    opacity: 0.72;
  }

  .u426-col {
    display: block;
    height: 26px;
    overflow: hidden;
  }

  .u426-col > span {
    display: flex;
    flex-direction: column;
    transform: translateY(calc(var(--d, 0) * -26px));
    transition: transform 0.42s cubic-bezier(0.22, 1, 0.36, 1);
    transition-delay: calc(var(--k, 0) * 24ms);
  }

  .u426-col > span b {
    display: block;
    flex: none;
    height: 26px;
    line-height: 26px;
    padding: 0 0.5px;
    font-weight: inherit;
    text-align: center;
  }

  .u426-title-val {
    max-width: 100%;
    height: 26px;
    line-height: 26px;
    font-family: var(--cui-font-heading);
    font-size: 1.125rem;
    font-weight: 700;
    letter-spacing: -0.02em;
    color: var(--cui-text-primary);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .u426-sec {
    max-width: 100%;
    font-family: var(--cui-font-mono);
    font-size: 11px;
    font-weight: 500;
    line-height: 1.25;
    color: var(--cui-text-secondary);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .u426-track {
    width: 100%;
    height: 6px;
    margin-top: 4px;
    background: color-mix(in srgb, var(--cui-line) 75%, var(--cui-surface-0));
    border-radius: 999px;
    overflow: hidden;
  }

  .u426-fill {
    display: block;
    height: 100%;
    background: var(--cui-primary);
    border-radius: 999px;
    transition: width 0.4s var(--cui-ease-out), background-color 0.25s ease;
  }

  .u426-fill.is-hi {
    background: var(--cui-warning);
  }

  .u426-fill.is-max {
    background: var(--cui-danger);
  }

  .u426-subgrid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 2px 10px;
    width: 100%;
    margin-top: 1px;
  }

  .u426-subitem {
    display: flex;
    align-items: center;
    gap: 5px;
    min-width: 0;
    font-size: 11px;
    line-height: 1.25;
    white-space: nowrap;
  }

  .u426-subdot {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    flex: none;
    background: var(--cui-text-tertiary);
  }

  .u426-subitem[data-tone='primary'] .u426-subdot {
    background: var(--cui-primary);
  }

  .u426-subitem[data-tone='success'] .u426-subdot {
    background: var(--cui-success);
  }

  .u426-subitem[data-tone='warning'] .u426-subdot {
    background: var(--cui-warning);
  }

  .u426-sublabel {
    color: var(--cui-text-tertiary);
    flex: none;
  }

  .u426-subval {
    color: var(--cui-text-primary);
    font-family: var(--cui-font-mono);
    font-weight: 600;
    font-variant-numeric: tabular-nums;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .u426-subitem[data-tone='muted'] .u426-subval {
    color: var(--cui-text-tertiary);
    font-weight: 500;
  }

  .u426-subitem[data-tone='primary'] .u426-subval {
    color: var(--cui-primary);
  }

  .u426-subitem[data-tone='warning'] .u426-subval {
    color: var(--cui-warning);
  }

  .v63-telemetry-bar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 10px 18px;
    padding: 12px 24px;
    border-top: 1px solid var(--cui-glass-border);
    background: color-mix(in srgb, var(--cui-surface-2) 68%, transparent);
  }

  .v63-pools {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
    min-width: 0;
  }

  .v63-pool-pill {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    padding: 3px 8px;
    border: 1px solid var(--cui-line);
    clip-path: var(--cui-chamfer-xs);
    background: color-mix(in srgb, var(--cui-surface-3) 72%, transparent);
    font-family: var(--cui-font-mono);
    font-size: 10.5px;
    font-variant-numeric: tabular-nums;
    color: var(--cui-text-secondary);
    white-space: nowrap;
  }

  .v63-pool-pill.is-busy {
    border-color: var(--cui-tone-primary-border);
    background: color-mix(in srgb, var(--cui-primary) 12%, var(--cui-surface-3));
    color: var(--cui-text-primary);
  }

  .v63-pool-pill.is-throttled {
    border-color: var(--cui-tone-warning-border);
    background: color-mix(in srgb, var(--cui-warning) 12%, var(--cui-surface-3));
  }

  .v63-pool-dot {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    flex: none;
    background: var(--cui-text-tertiary);
  }

  .v63-pool-pill.is-busy .v63-pool-dot {
    background: var(--cui-primary);
  }

  .v63-pool-pill.is-throttled .v63-pool-dot {
    background: var(--cui-warning);
  }

  .v63-pool-name {
    font-weight: 700;
    letter-spacing: 0.03em;
  }

  .v63-pool-units {
    font-weight: 700;
    color: var(--cui-text-primary);
  }

  .v63-pool-flag {
    padding: 0 4px;
    font-size: 9.5px;
    font-weight: 700;
  }

  .v63-pool-flag.is-warn {
    color: var(--cui-warning);
  }

  .v63-pool-flag.is-vip {
    color: var(--cui-primary);
  }

  .v63-governor {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px 12px;
    min-width: 0;
    margin-left: auto;
    font-family: var(--cui-font-mono);
    font-size: 10.5px;
    font-variant-numeric: tabular-nums;
  }

  .v63-gov-zone[data-zone='ORANGE'] :global(.cui-badge) {
    color: var(--cui-warning);
  }

  .v63-gov-metric {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    color: var(--cui-text-secondary);
    white-space: nowrap;
  }

  .v63-gov-metric b {
    color: var(--cui-text-primary);
    font-weight: 700;
  }

  .v63-gov-k {
    color: var(--cui-text-tertiary);
    font-family: var(--cui-font-body);
    font-size: 11px;
    font-weight: 500;
  }

  .v63-gov-sub {
    color: var(--cui-text-tertiary);
  }

  .v63-gov-warn {
    color: var(--cui-warning);
    font-weight: 700;
  }

  @media (max-width: 1080px) {
    .u426-cd {
      grid-template-columns: repeat(2, minmax(0, 1fr));
    }

    .u426-cd > li:nth-child(odd)::before {
      display: none;
    }

    .u426-cd > li:nth-child(n + 3)::before {
      display: block;
      left: 12px;
      right: 12px;
      top: 0;
      bottom: auto;
      width: auto;
      height: 1px;
    }
  }

  @media (max-width: 600px) {
    .u426-cd {
      grid-template-columns: 1fr;
    }

    .u426-cd > li + li::before,
    .u426-cd > li:nth-child(odd)::before {
      display: block;
      left: 12px;
      right: 12px;
      top: 0;
      bottom: auto;
      width: auto;
      height: 1px;
    }

    .u426-cd > li:first-child::before {
      display: none;
    }

    .u426-c {
      min-height: 0;
      padding: var(--cui-space-sm) var(--cui-space-md);
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .u426-col > span,
    .u426-fill,
    .u426-btn {
      transition: none !important;
    }
  }
</style>
