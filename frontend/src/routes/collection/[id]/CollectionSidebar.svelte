<script lang="ts">
  import { Badge } from '@media-set/core-ui';
  import type { TMDBCollection } from '$lib/services/tmdb';

  interface Stats {
    total_parts: number;
    owned: number;
    avg_score: number;
    total_votes: number;
  }

  interface Props {
    collection: TMDBCollection | null;
    collectionId: string;
    stats: Stats | null;
  }

  let { collection, collectionId, stats }: Props = $props();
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
        <div class="telemetry-row">
          <span class="tel-label">TOTAL_VOTES</span>
          <span class="tel-value">{stats.total_votes.toLocaleString()}</span>
        </div>
      {/if}
    </div>

    <div class="holographic-wave"></div>
  </div>

  <div class="action-panel glass-panel">
    <button class="tactical-btn" onclick={() => window.history.back()}>
      <span class="material-icons">arrow_back</span>
      RETREAT_TO_PREVIOUS
    </button>
  </div>
</aside>

<style>
  .sidebar-column {
    display: flex;
    flex-direction: column;
    gap: 1.5rem;
  }
  .glass-panel {
    background: #080a0fb3;
    border: 1px solid rgba(255, 255, 255, 0.08);
    -webkit-backdrop-filter: blur(20px);
    backdrop-filter: blur(20px);
    padding: 2rem;
    position: relative;
    clip-path: polygon(
      0% 0%,
      calc(100% - 20px) 0%,
      100% 20px,
      100% 100%,
      20px 100%,
      0% calc(100% - 20px)
    );
  }
  .section-badge {
    position: absolute;
    top: -12px;
    right: 2rem;
    font-family: var(--font-mono, monospace);
    font-size: 0.6rem;
    font-weight: 900;
    color: var(--color-primary, #00f3ff);
    background: #080a0f;
    padding: 0.25rem 0.75rem;
    letter-spacing: 0.15em;
    border: 1px solid rgba(0, 243, 255, 0.3);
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
    border-bottom: 1px solid rgba(255, 255, 255, 0.03);
  }
  .tel-label {
    font-family: var(--font-mono, monospace);
    font-size: 0.6rem;
    font-weight: 800;
    color: #64748b;
  }
  .tel-value {
    font-family: var(--font-mono, monospace);
    font-size: 0.8rem;
    font-weight: 700;
    color: #fff;
  }
  .terminal-green {
    color: #00ff80;
    text-shadow: 0 0 10px rgba(0, 255, 128, 0.3);
  }
  .terminal-amber {
    color: #fbbf24;
    text-shadow: 0 0 10px rgba(251, 191, 36, 0.3);
  }
  .terminal-red {
    color: #ff6464;
    text-shadow: 0 0 10px rgba(255, 100, 100, 0.3);
  }
  .holographic-wave {
    position: absolute;
    bottom: 0;
    left: 0;
    right: 0;
    height: 2px;
    background: linear-gradient(
      90deg,
      transparent,
      var(--color-primary, #00f3ff),
      transparent
    );
    opacity: 0.3;
  }
  .action-panel {
    padding: 1.5rem;
  }
  .tactical-btn {
    width: 100%;
    background: transparent;
    border: 1px solid rgba(255, 255, 255, 0.1);
    color: #fff;
    padding: 1rem;
    font-family: var(--font-mono, monospace);
    font-size: 0.7rem;
    font-weight: 800;
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 0.75rem;
    cursor: pointer;
    transition: all 0.3s;
    clip-path: polygon(
      8px 0%,
      100% 0%,
      100% calc(100% - 8px),
      calc(100% - 8px) 100%,
      0% 100%,
      0% 8px
    );
  }
  .tactical-btn:hover {
    background: #ffffff0d;
    border-color: var(--color-primary, #00f3ff);
    color: var(--color-primary, #00f3ff);
    transform: translateY(-2px);
  }
  .tactical-btn .material-icons {
    font-size: 1.2rem;
  }
  @media (max-width: 1024px) {
    .glass-panel {
      padding: 1.25rem;
      clip-path: none;
    }
  }
  @media (max-width: 768px) {
    .sidebar-column {
      display: none;
    }
  }
</style>