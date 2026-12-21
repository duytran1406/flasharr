<script lang="ts">
  import { Activity } from 'lucide-svelte';
  import SpeedGraph from '../SpeedGraph.svelte';

  interface Props {
    speedHistory: number[];
    sessionPeak: number;
    sessionTotalBytes: number;
    currentSpeedValue: string;
    currentSpeedUnit: string;
    activeStreams?: number;
  }

  let {
    speedHistory,
    sessionPeak,
    sessionTotalBytes,
    currentSpeedValue,
    currentSpeedUnit,
    activeStreams = 0,
  }: Props = $props();

  let isTransferring = $derived(Number.parseFloat(currentSpeedValue) > 0);

  function formatBytes(bytes: number): string {
    if (bytes === 0) return '0 B';
    const k = 1024;
    const sizes = ['B', 'KB', 'MB', 'GB', 'TB'];
    const i = Math.floor(Math.log(bytes) / Math.log(k));
    return parseFloat((bytes / Math.pow(k, i)).toFixed(1)) + ' ' + sizes[i];
  }
</script>

<section class="premium-card netflow-section no-hover-lift" aria-label="Live bandwidth telemetry">
  <div class="card-header-premium">
    <Activity size={18} aria-hidden="true" />
    <h2 class="label-text">Netflow telemetry</h2>
    <span class="stream-state" class:live={isTransferring}>
      {#if isTransferring}
        {activeStreams > 0 ? `${activeStreams} ACTIVE` : 'LIVE'}
      {:else}
        IDLE
      {/if}
    </span>
  </div>

  <div class="netflow-telemetry">
    <div class="telemetry-main">
      <div class="core-text">
        <span class="v">{currentSpeedValue}</span>
        <span class="u">{currentSpeedUnit}</span>
      </div>
      <div class="telemetry-label">Download speed</div>
    </div>

    <div class="telemetry-sub">
      <div class="sub-item">
        <span class="l">Peak</span>
        <span class="v">{sessionPeak.toFixed(1)} <small>MB/s</small></span>
      </div>
      <div class="sub-separator" aria-hidden="true"></div>
      <div class="sub-item">
        <span class="l">Session</span>
        <span class="v">{formatBytes(sessionTotalBytes)}</span>
      </div>
    </div>
  </div>

  <div class="chart-wrapper">
    <SpeedGraph data={speedHistory} labels={new Array(30).fill('')} />
  </div>
</section>

<style>
  .netflow-section {
    display: flex;
    flex-direction: column;
    gap: 0.55rem;
    min-height: 0;
  }

  .stream-state {
    margin-left: auto;
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    font-size: var(--cui-text-xs);
    font-weight: 800;
    letter-spacing: normal;
    color: var(--cui-text-secondary);
  }

  .stream-state.live {
    color: var(--cui-primary);
  }

  .netflow-telemetry {
    flex-wrap: wrap;
    position: relative;
    z-index: 1;
    display: flex;
    align-items: flex-end;
    justify-content: space-between;
    gap: 0.75rem;
    flex-shrink: 0;
    min-width: 0;
  }

  .telemetry-main {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 0.18rem;
    min-width: 0;
  }

  .core-text {
    display: flex;
    align-items: baseline;
    gap: 0.3rem;
  }

  .core-text .v {
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    font-size: var(--cui-text-2xl);
    font-weight: 900;
    letter-spacing: -0.03em;
    color: var(--cui-text-primary);
    line-height: 0.95;
  }

  .core-text .u {
    font-family: var(--cui-font-mono);
    font-size: 0.76rem;
    font-weight: 700;
    color: var(--cui-primary);
  }

  .telemetry-label {
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-weight: 800;
    letter-spacing: normal;
    color: var(--cui-text-secondary);
  }

  .telemetry-sub {
    display: flex;
    align-items: center;
    gap: 0.85rem;
    flex-shrink: 0;
  }

  .sub-item {
    display: flex;
    flex-direction: column;
    gap: 0.1rem;
  }

  .sub-item .l {
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-weight: 800;
    letter-spacing: 0.08em;
    color: var(--cui-text-secondary);
  }

  .sub-item .v {
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    font-size: 0.76rem;
    font-weight: 700;
    color: var(--cui-text-primary);
    white-space: nowrap;
  }

  .sub-item .v small {
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
  }

  .sub-separator {
    width: 1px;
    height: 22px;
    background: var(--cui-glass-border);
    flex-shrink: 0;
  }

  .chart-wrapper {
    position: relative;
    z-index: 1;
    flex: 1;
    min-height: 58px;
    width: 100%;
  }

  @media (max-height: 780px) {
    .netflow-section {
      gap: 0.38rem;
    }

    .core-text .v {
      font-size: var(--cui-text-xl);
    }
  }
</style>
