<script lang="ts">
  import { Activity, Cpu, Gauge, Radio, Zap } from 'lucide-svelte';
  import { Badge } from '@media-set/core-ui';
  import type { DubbingBatchRecord, DubbingHealthResponse } from '$lib/api/dubbing';
  import { computeThroughputMetrics, extractTelemetry } from './dubbingManagementHelpers';

  interface Props {
    health: DubbingHealthResponse | null;
    batches: DubbingBatchRecord[];
    connectionState: 'connected' | 'disconnected' | 'reconnecting' | 'unknown';
    onOpenTelemetry?: () => void;
  }

  let { health, batches, connectionState, onOpenTelemetry }: Props = $props();

  const t = $derived(extractTelemetry(health));
  const throughput = $derived(computeThroughputMetrics(batches, health));

  const gpuUsedPct = $derived(
    t.gpuUsedMb != null && t.gpuTotalMb != null && t.gpuTotalMb > 0
      ? Math.max(0, Math.min(100, Math.round((t.gpuUsedMb / t.gpuTotalMb) * 100)))
      : null,
  );

  const governorTone = $derived<'success' | 'warning' | 'danger' | 'neutral'>(
    t.governor?.zone === 'RED'
      ? 'danger'
      : t.governor?.zone === 'ORANGE' || t.governor?.zone === 'YELLOW'
        ? 'warning'
        : t.governor
          ? 'success'
          : 'neutral',
  );

  const sseMeta = $derived.by(() => {
    switch (connectionState) {
      case 'connected':
        return { label: 'SSE Live', tone: 'success' as const };
      case 'reconnecting':
        return { label: 'SSE Reconnecting', tone: 'warning' as const };
      case 'disconnected':
        return { label: 'SSE Offline', tone: 'danger' as const };
      default:
        return { label: 'SSE Idle', tone: 'neutral' as const };
    }
  });

  function shortPoolLabel(key: string): string {
    switch (key) {
      case 'probe_nfs':
        return 'PRB';
      case 'gpu_vram':
        return 'GPU';
      case 'cpu_dsp':
        return 'DSP';
      case 'llm_net':
        return 'LLM';
      case 'tts_synth':
        return 'TTS';
      case 'publish_io':
        return 'PUB';
      default:
        return key.slice(0, 3).toUpperCase();
    }
  }

  function fmtVram(): string {
    if (t.gpuUsedMb != null && t.gpuTotalMb != null && t.gpuTotalMb > 0) {
      return `${(t.gpuUsedMb / 1024).toFixed(1)}/${(t.gpuTotalMb / 1024).toFixed(1)}G`;
    }
    if (t.gpuFreeMb != null) {
      return `${(t.gpuFreeMb / 1024).toFixed(1)}G free`;
    }
    return '—';
  }
</script>

<div class="dst" role="region" aria-label="Sticky telemetry strip">
  <div class="dst-group dst-rates">
    <div class="dst-metric" title="Completed episodes per hour">
      <Zap size={12} aria-hidden="true" />
      <span class="dst-k">eps/hr</span>
      <b class="dst-v">{throughput.epsPerHr}</b>
    </div>
    <span class="dst-sep" aria-hidden="true"></span>
    <div class="dst-metric" title="Synthesized cues per minute">
      <Activity size={12} aria-hidden="true" />
      <span class="dst-k">cues/min</span>
      <b class="dst-v">{throughput.cuesPerMin}</b>
    </div>
  </div>

  <div class="dst-group dst-pools" aria-label="5-Pool slot utilization">
    {#if t.pools.length > 0}
      {#each t.pools as pool (pool.name)}
        <span
          class="dst-pool"
          class:is-busy={pool.reservedUnits > 0}
          class:is-throttled={pool.throttled}
          title={`${pool.label}: ${pool.reservedUnits}/${pool.dynamicMaxUnits} slots`}
        >
          <span class="dst-pool-k">{shortPoolLabel(pool.name)}</span>
          <b>{pool.reservedUnits}/{pool.dynamicMaxUnits}</b>
        </span>
      {/each}
    {:else}
      <span class="dst-muted">Workers: all idle</span>
    {/if}
  </div>

  <div class="dst-group dst-hw">
    <div class="dst-metric" title={t.gpuName}>
      <Cpu size={12} aria-hidden="true" />
      <span class="dst-k">GPU</span>
      <b class="dst-v">
        {#if gpuUsedPct != null}{gpuUsedPct}% · {/if}{fmtVram()}
      </b>
    </div>

    <span class="dst-sep" aria-hidden="true"></span>

    <div class="dst-metric" title="System resource pressure status">
      <Gauge size={12} aria-hidden="true" />
      <span class="dst-k">Gov</span>
      <Badge tone={governorTone} size="xs" dot mono>
        {t.governor?.zone ?? 'OK'}
      </Badge>
    </div>

    <span class="dst-sep" aria-hidden="true"></span>

    {#if onOpenTelemetry}
      <button
        type="button"
        class="dst-sse-btn"
        onclick={onOpenTelemetry}
        aria-label={`Live stream status: ${sseMeta.label}. Open Telemetry view.`}
      >
        <Radio size={12} aria-hidden="true" />
        <Badge tone={sseMeta.tone} size="xs" dot mono>{sseMeta.label}</Badge>
      </button>
    {:else}
      <div class="dst-sse" aria-label={`Live stream status: ${sseMeta.label}`}>
        <Radio size={12} aria-hidden="true" />
        <Badge tone={sseMeta.tone} size="xs" dot mono>{sseMeta.label}</Badge>
      </div>
    {/if}
  </div>
</div>

<style>
  .dst {
    position: sticky;
    top: 0;
    z-index: 25;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
    height: 64px;
    min-height: 64px;
    padding: 0 16px;
    overflow-x: auto;
    scrollbar-width: none;
    background: color-mix(in srgb, var(--cui-surface-1, #0c0e14) 92%, transparent);
    backdrop-filter: blur(14px);
    -webkit-backdrop-filter: blur(14px);
    border: 1px solid color-mix(in srgb, var(--cui-line) 90%, var(--cui-primary) 10%);
    clip-path: var(--cui-chamfer-sm);
    box-shadow: 0 8px 20px -14px rgba(0, 0, 0, 0.7);
  }

  .dst::-webkit-scrollbar {
    display: none;
  }

  .dst-group {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
    flex: none;
  }

  .dst-pools {
    flex: 0 1 auto;
    justify-content: center;
    gap: 6px;
  }

  .dst-metric {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    font-family: var(--cui-font-mono);
    font-size: 0.72rem;
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
    color: var(--cui-text-secondary);
  }

  .dst-metric :global(svg),
  .dst-sse :global(svg),
  .dst-sse-btn :global(svg) {
    color: var(--cui-primary);
    flex: none;
  }

  .dst-k {
    font-size: 0.68rem;
    font-family: var(--cui-font-body);
    font-weight: 500;
    color: var(--cui-text-tertiary);
  }

  .dst-v {
    color: var(--cui-text-primary);
    font-weight: 700;
  }

  .dst-sep {
    width: 1px;
    height: 18px;
    background: var(--cui-line);
    flex: none;
  }

  .dst-pool {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    padding: 3px 7px;
    border: 1px solid var(--cui-line);
    background: color-mix(in srgb, var(--cui-surface-2) 85%, transparent);
    font-family: var(--cui-font-mono);
    font-size: 0.68rem;
    font-variant-numeric: tabular-nums;
    color: var(--cui-text-secondary);
    clip-path: var(--cui-chamfer-xs);
    white-space: nowrap;
  }

  .dst-pool.is-busy {
    border-color: var(--cui-tone-primary-border);
    background: color-mix(in srgb, var(--cui-primary) 14%, var(--cui-surface-2));
    color: var(--cui-text-primary);
  }

  .dst-pool.is-throttled {
    border-color: var(--cui-tone-warning-border);
    background: color-mix(in srgb, var(--cui-warning) 14%, var(--cui-surface-2));
  }

  .dst-pool-k {
    font-size: 0.62rem;
    font-weight: 700;
    color: var(--cui-text-tertiary);
    letter-spacing: 0.04em;
  }

  .dst-pool.is-busy .dst-pool-k {
    color: var(--cui-primary);
  }

  .dst-muted {
    font-family: var(--cui-font-mono);
    font-size: 0.68rem;
    color: var(--cui-text-tertiary);
  }

  .dst-sse {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    white-space: nowrap;
  }

  .dst-sse-btn {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    padding: 3px 6px;
    border: 1px solid transparent;
    background: transparent;
    cursor: pointer;
    clip-path: var(--cui-chamfer-xs);
    white-space: nowrap;
    transition: border-color 0.15s ease, background-color 0.15s ease;
  }

  .dst-sse-btn:hover {
    border-color: var(--cui-line);
    background: var(--cui-surface-2);
  }

  .dst-sse-btn:focus-visible {
    outline: 2px solid var(--cui-primary);
    outline-offset: 1px;
  }
</style>
