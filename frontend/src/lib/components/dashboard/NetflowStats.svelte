<script lang="ts">
  import { Activity } from 'lucide-svelte';
  import SpeedGraph from './SpeedGraph.svelte';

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

  let sample = $state<number | null>(null);
  let isTransferring = $derived(Number.parseFloat(currentSpeedValue) > 0);

  function formatBytes(bytes: number): string {
    if (bytes === 0) return '0 B';
    const k = 1024;
    const sizes = ['B', 'KB', 'MB', 'GB', 'TB'];
    const i = Math.floor(Math.log(bytes) / Math.log(k));
    return parseFloat((bytes / Math.pow(k, i)).toFixed(1)) + ' ' + sizes[i];
  }
</script>

<section class="netflow-panel bento-card" aria-label="Live bandwidth telemetry">
  <div class="bento-head">
    <Activity size={18} aria-hidden="true" />
    <h2>Netflow</h2>
    {#if isTransferring}
      <span class="cui-status" data-tone="success">
        {activeStreams > 0 ? `${activeStreams} active` : 'Live'}
      </span>
    {/if}
  </div>
  <div class="netflow-telemetry">
    <dl>
      <div class="current-speed">
        <dt>{sample === null ? 'Download' : 'Sample'}</dt>
        <dd>
          {#if sample === null}
            <strong>{currentSpeedValue}</strong> {currentSpeedUnit}
          {:else}
            <strong>{speedHistory[sample].toFixed(2)}</strong> MB/s
          {/if}
        </dd>
      </div>
      <div>
        <dt>Peak</dt>
        <dd>{sessionPeak.toFixed(1)} MB/s</dd>
      </div>
      <div>
        <dt>Session</dt>
        <dd>{formatBytes(sessionTotalBytes)}</dd>
      </div>
    </dl>
    <SpeedGraph data={speedHistory} bind:sample />
  </div>
</section>

<style>
  .netflow-panel {
    min-width: 0;
  }
  h2 {
    flex: 1;
  }
  .netflow-telemetry {
    padding: var(--cui-space-md);
  }
  dl {
    display: flex;
    align-items: flex-end;
    flex-wrap: wrap;
    justify-content: space-between;
    gap: var(--cui-space-xs);
    margin: 0 0 var(--cui-space-xs);
    text-align: right;
  }
  dt {
    color: var(--cui-text-secondary);
    font-size: var(--cui-text-xs);
  }
  dd {
    margin: var(--cui-space-xxs) 0 0;
    color: var(--cui-text-primary);
    font: 600 var(--cui-text-xs)/1.25 var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }
  .current-speed {
    text-align: start;
  }
  .current-speed strong {
    font: 700 var(--cui-text-2xl)/1 var(--cui-font-heading);
    font-variant-numeric: tabular-nums;
    color: var(--cui-primary);
  }
</style>
