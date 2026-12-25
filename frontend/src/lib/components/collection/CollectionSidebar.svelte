<script lang="ts">
  import { ArrowLeft } from 'lucide-svelte';
  import { Button } from '@media-set/core-ui';

  interface Stats {
    total_parts: number;
    owned: number;
    avg_score: number;
  }

  interface Props {
    collectionId: string;
    stats: Stats | null;
  }

  let { collectionId, stats }: Props = $props();
</script>

<aside class="sidebar-column">
  <div class="telemetry-panel glass-panel">
    <div class="section-badge">TELEMETRY</div>
    <div class="telemetry-rows">
      <div class="telemetry-row">
        <span class="tel-label">OBJECT_ID</span>
        <span class="tel-value">#{collectionId}</span>
      </div>
      <div class="telemetry-row">
        <span class="tel-label">ACCESS_LEVEL</span>
        <span class="tel-value terminal-green">COMMANDER</span>
      </div>
      {#if stats}
        <div class="telemetry-row">
          <span class="tel-label">LIBRARY_STATUS</span>
          <span
            class="tel-value"
            class:terminal-green={stats.owned === stats.total_parts}
            class:terminal-amber={stats.owned > 0 && stats.owned < stats.total_parts}
            class:terminal-red={stats.owned === 0}
          >
            {stats.owned === stats.total_parts ? 'COMPLETE' : `${stats.owned}/${stats.total_parts}`}
          </span>
        </div>
      {/if}
    </div>

    <div class="holographic-wave"></div>
  </div>

  <div class="action-panel glass-panel">
    <Button variant="ghost" width="100%" onclick={() => window.history.back()}>
      <ArrowLeft size={16} aria-hidden="true" /> Back to Previous
    </Button>
  </div>
</aside>

<style>
  .sidebar-column {
    display: flex;
    flex-direction: column;
    gap: 1.5rem;
  }
  .glass-panel {
    background: var(--cui-glass);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-md);
    -webkit-backdrop-filter: blur(20px);
    backdrop-filter: blur(20px);
    padding: 2rem;
    position: relative;
  }
  .section-badge {
    position: absolute;
    top: -12px;
    right: 2rem;
    font-family: var(--cui-font-mono);
    font-size: 0.6rem;
    font-weight: 900;
    color: var(--cui-primary);
    background: var(--cui-surface-2);
    padding: 0.25rem 0.75rem;
    letter-spacing: 0.15em;
    border: 1px solid color-mix(in srgb, var(--cui-primary) 30%, var(--cui-glass-border));
  }
  .telemetry-rows {
    display: flex;
    flex-direction: column;
    gap: 1rem;
  }
  .telemetry-row {
    display: flex;
    justify-content: space-between;
    align-items: center;
    padding-bottom: 0.75rem;
    border-bottom: 1px solid var(--cui-glass-border);
  }
  .tel-label {
    font-family: var(--cui-font-mono);
    font-size: 0.6rem;
    font-weight: 800;
    color: var(--cui-text-tertiary);
  }
  .tel-value {
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    font-size: 0.8rem;
    font-weight: 700;
    color: var(--cui-text-primary);
  }
  .terminal-green {
    color: var(--cui-secondary);
    text-shadow: 0 0 10px color-mix(in srgb, var(--cui-secondary) 28%, transparent);
  }
  .terminal-amber {
    color: var(--cui-gold);
    text-shadow: 0 0 10px color-mix(in srgb, var(--cui-gold) 28%, transparent);
  }
  .terminal-red {
    color: var(--cui-danger);
    text-shadow: 0 0 10px color-mix(in srgb, var(--cui-danger) 28%, transparent);
  }
  .holographic-wave {
    position: absolute;
    bottom: 0;
    left: 0;
    right: 0;
    height: 2px;
    background: linear-gradient(90deg, transparent, var(--cui-primary), transparent);
    opacity: 0.35;
  }
  .action-panel {
    padding: 1.5rem;
  }
  @media (max-width: 1024px) {
    .glass-panel {
      padding: 1.25rem;
    }
  }
  @media (max-width: 768px) {
    .sidebar-column {
      display: none;
    }
  }
</style>
