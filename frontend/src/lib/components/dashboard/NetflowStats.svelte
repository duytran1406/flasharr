<script lang="ts">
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
    <span class="header-pulse" class:live={isTransferring} aria-hidden="true"></span>
    <span class="label-text">NETFLOW TELEMETRY</span>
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
      <div class="telemetry-label">INBOUND BITRATE</div>
    </div>

    <div class="telemetry-sub">
      <div class="sub-item">
        <span class="l">PEAK</span>
        <span class="v">{sessionPeak.toFixed(1)} <small>MB/s</small></span>
      </div>
      <div class="sub-separator" aria-hidden="true"></div>
      <div class="sub-item">
        <span class="l">SESSION</span>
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
    --card-accent: var(--cui-primary);
    display: flex;
    flex-direction: column;
    gap: 0.55rem;
    min-height: 0;
  }

  .header-pulse {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--cui-text-tertiary);
    flex-shrink: 0;
    transition:
      background var(--cui-duration-base) var(--cui-ease-standard),
      box-shadow var(--cui-duration-base) var(--cui-ease-standard);
  }

  .header-pulse.live {
    background: var(--cui-primary);
    box-shadow: 0 0 10px color-mix(in srgb, var(--cui-primary) 80%, transparent);
  }

  .stream-state {
    margin-left: auto;
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    font-size: 0.58rem;
    font-weight: 800;
    letter-spacing: 0.12em;
    color: var(--cui-text-tertiary);
  }

  .stream-state.live {
    color: var(--cui-primary);
  }

  .netflow-telemetry {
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
    font-size: 1.95rem;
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
    font-size: 0.54rem;
    font-weight: 800;
    letter-spacing: 0.12em;
    color: var(--cui-text-tertiary);
  }

  .telemetry-sub {
    display: flex;
    align-items: center;
    gap: 0.85rem;
    padding: 0.42rem 0.75rem;
    border-radius: var(--cui-radius-sm, 6px);
    background: color-mix(in srgb, var(--cui-surface-0) 52%, transparent);
    border: 1px solid var(--cui-glass-border);
    flex-shrink: 0;
  }

  .sub-item {
    display: flex;
    flex-direction: column;
    gap: 0.1rem;
  }

  .sub-item .l {
    font-family: var(--cui-font-mono);
    font-size: 0.5rem;
    font-weight: 800;
    letter-spacing: 0.08em;
    color: var(--cui-text-tertiary);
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
    font-size: 0.6rem;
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
      font-size: 1.65rem;
    }
  }
</style>
