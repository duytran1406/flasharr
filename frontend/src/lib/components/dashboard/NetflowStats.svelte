<script lang="ts">
  import { untrack } from 'svelte';
  import { engineStats } from '$lib/stores/downloads.svelte';
  import SpeedGraph from '$lib/components/SpeedGraph.svelte';

  let stats = $derived($engineStats);

  let speedHistory = $state<number[]>(Array.from({ length: 30 }, () => 0));
  let sessionPeak = $state(0);
  let sessionTotalBytes = $state(0);

  let speedValueParts = $derived.by(() => {
    const bytes = stats.total_speed || 0;
    if (bytes === 0) return { v: '0.0', u: 'MB/s' };
    const k = 1024;
    const sizes = ['B/s', 'KB/s', 'MB/s', 'GB/s', 'TB/s'];
    const i = Math.floor(Math.log(bytes) / Math.log(k));
    const val = parseFloat((bytes / Math.pow(k, i)).toFixed(i >= 2 ? 1 : 0));
    return { v: val.toString(), u: sizes[i] };
  });

  $effect(() => {
    const speed = stats.total_speed;
    const speedMBps = speed / (1024 * 1024);

    untrack(() => {
      speedHistory = [...speedHistory.slice(1), speedMBps];
      if (speedMBps > sessionPeak) {
        sessionPeak = speedMBps;
      }
      sessionTotalBytes += speed;
    });
  });

  function formatBytes(bytes: number): string {
    if (bytes === 0) return '0 B';
    const k = 1024;
    const sizes = ['B', 'KB', 'MB', 'GB', 'TB'];
    const i = Math.floor(Math.log(bytes) / Math.log(k));
    return parseFloat((bytes / Math.pow(k, i)).toFixed(2)) + ' ' + sizes[i];
  }
</script>

<section class="premium-card netflow-section">
  <div class="card-header-premium">
    <span class="material-icons">insights</span>
    <span class="label-text">NETFLOW STATISTIC</span>
  </div>

  <div class="netflow-telemetry">
    <div class="telemetry-main">
      <div class="telemetry-core">
        <span class="material-icons dl-pulse">settings_input_antenna</span>
        <div class="core-text">
          <span class="v">{speedValueParts.v}</span>
          <span class="u">{speedValueParts.u}</span>
        </div>
      </div>
      <div class="telemetry-label">INBOUND BITRATE</div>
    </div>

    <div class="telemetry-sub">
      <div class="sub-item">
        <span class="l">SESSION PEAK</span>
        <span class="v">{sessionPeak.toFixed(1)} <small>MB/s</small></span>
      </div>
      <div class="sub-separator"></div>
      <div class="sub-item">
        <span class="l">SESSION DATA</span>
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
    min-height: 0;
  }

  .premium-card {
    background: var(--cui-glass, rgba(8, 10, 15, 0.8));
    backdrop-filter: blur(24px);
    -webkit-backdrop-filter: blur(24px);
    border: 1px solid var(--cui-glass-border, rgba(255, 255, 255, 0.08));
    border-left: 1px solid var(--card-accent, var(--cui-primary));
    border-radius: var(--cui-radius-md, 12px);
    position: relative;
    padding: 1.25rem;
    display: flex;
    flex-direction: column;
    min-height: 0;
    box-shadow: var(--cui-shadow-glass, 0 4px 24px rgba(0, 0, 0, 0.4));
  }

  :global(.card-header-premium) {
    display: flex;
    align-items: center;
    gap: 0.75rem;
    margin-bottom: 1.25rem;
    padding: 0 0.5rem;
    flex-shrink: 0;
  }

  :global(.card-header-premium .material-icons) {
    font-size: 1.1rem;
    color: var(--cui-text-muted);
    opacity: 0.8;
  }

  :global(.card-header-premium .label-text) {
    font-size: 0.65rem;
    font-weight: 900;
    letter-spacing: 0.2rem;
    color: var(--cui-text-muted);
    font-family: var(--cui-font-mono, monospace);
  }

  .netflow-telemetry {
    display: flex;
    align-items: flex-end;
    justify-content: space-between;
    gap: 1.5rem;
    margin-bottom: 1rem;
    padding: 0 0.5rem;
  }

  .telemetry-main {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 0;
  }

  .telemetry-core {
    display: flex;
    align-items: center;
    gap: 0.5rem;
  }

  .telemetry-core .material-icons {
    font-size: 1.5rem;
    color: var(--cui-primary);
  }

  .dl-pulse {
    animation: pulse-icon 2s ease-in-out infinite;
  }

  @keyframes pulse-icon {
    0%,
    100% {
      opacity: 0.6;
    }
    50% {
      opacity: 1;
    }
  }

  .core-text {
    display: flex;
    align-items: baseline;
    gap: 0.25rem;
  }

  .core-text .v {
    font-size: 2rem;
    font-weight: 900;
    color: var(--cui-text-primary);
    font-family: var(--cui-font-mono, monospace);
    line-height: 1;
  }

  .core-text .u {
    font-size: 0.8rem;
    font-weight: 700;
    color: var(--cui-text-muted);
    font-family: var(--cui-font-mono, monospace);
  }

  .telemetry-label {
    font-size: 0.55rem;
    font-weight: 800;
    color: var(--cui-text-muted);
    letter-spacing: 0.1rem;
    font-family: var(--cui-font-mono, monospace);
    opacity: 0.6;
    margin-top: 0.2rem;
  }

  .telemetry-sub {
    display: flex;
    align-items: center;
    gap: 1.25rem;
    background: rgba(255, 255, 255, 0.02);
    padding: 0.5rem 1rem;
    border-radius: 6px;
    border: 1px solid rgba(255, 255, 255, 0.03);
  }

  .sub-item {
    display: flex;
    flex-direction: column;
    gap: 0.1rem;
  }

  .sub-item .l {
    font-size: 0.5rem;
    font-weight: 800;
    color: var(--cui-text-muted);
    letter-spacing: 0.05rem;
    opacity: 0.5;
  }

  .sub-item .v {
    font-size: 0.8rem;
    font-weight: 700;
    color: var(--cui-text-primary);
    font-family: var(--cui-font-mono, monospace);
  }

  .sub-item .v small {
    font-size: 0.6rem;
    opacity: 0.7;
  }

  .sub-separator {
    width: 1px;
    height: 20px;
    background: rgba(255, 255, 255, 0.1);
  }

  .chart-wrapper {
    flex: 1;
    margin-top: 0.5rem;
    position: relative;
    min-height: 120px;
    width: 100%;
  }

  :global(.netflow-section .glass-card) {
    background: transparent !important;
    border: none !important;
    padding: 0 !important;
    box-shadow: none !important;
  }
</style>
