<script lang="ts">
  import { home } from '$lib/stores/home.svelte';

  let state = $derived(home.health);

  function radarrService() {
    return state.services.find((s) => s.plugin === 'radarr');
  }

  function sonarrService() {
    return state.services.find((s) => s.plugin === 'sonarr');
  }

  let radarr = $derived(radarrService());
  let sonarr = $derived(sonarrService());

  function isOnline(service: { enabled: boolean; healthy: boolean | null } | undefined): boolean {
    if (!service) return false;
    return service.enabled && service.healthy !== false;
  }
</script>

<div class="status-card-v5 card-system">
  <div class="sc-head">
    <span class="material-icons sc-icon">dns</span>
    <span class="sc-label">SYSTEM HEALTH</span>
  </div>
  <div class="sc-banner green-banner">
    <div class="banner-dots"></div>
    {#if state.loading}
      <div class="sc-loading">
        <div class="pulse-ring"></div>
      </div>
    {:else}
      <div class="health-nodes">
        <div class="health-node" class:online={isOnline(radarr)} title="Radarr Status">
          <div class="node-icon-wrap">
            <img
              src="https://cdn.jsdelivr.net/gh/homarr-labs/dashboard-icons/png/radarr.png"
              alt="Radarr"
            />
            <span class="pulse-dot"></span>
          </div>
          <span class="node-label">{isOnline(radarr) ? 'ONLINE' : 'OFFLINE'}</span>
        </div>
        <div class="health-node" class:online={isOnline(sonarr)} title="Sonarr Status">
          <div class="node-icon-wrap">
            <img
              src="https://cdn.jsdelivr.net/gh/homarr-labs/dashboard-icons/png/sonarr.png"
              alt="Sonarr"
            />
            <span class="pulse-dot"></span>
          </div>
          <span class="node-label">{isOnline(sonarr) ? 'ONLINE' : 'OFFLINE'}</span>
        </div>
      </div>
    {/if}
  </div>
</div>

<style>
  .status-card-v5 {
    position: relative;
    display: flex;
    flex-direction: column;
    background: var(--cui-glass, rgba(8, 10, 15, 0.8));
    backdrop-filter: blur(24px);
    -webkit-backdrop-filter: blur(24px);
    border: 1px solid
      color-mix(in srgb, var(--card-accent, rgba(255, 255, 255, 0.08)) 30%, transparent);
    border-radius: var(--cui-radius-md, 12px);
    overflow: hidden;
    color: inherit;
    transition:
      transform 250ms cubic-bezier(0.16, 1, 0.3, 1),
      border-color 250ms,
      box-shadow 350ms;
    box-shadow: var(--cui-shadow-glass, 0 4px 24px rgba(0, 0, 0, 0.4));
  }

  .card-system {
    --card-accent: var(--cui-success);
  }

  .sc-head {
    display: flex;
    align-items: center;
    gap: 0.55rem;
    padding: 0.55rem 0.85rem;
    flex-shrink: 0;
    position: relative;
    z-index: 2;
    border-bottom: 1px solid var(--cui-glass-border);
    background: var(--cui-surface-hover);
  }

  .sc-icon {
    font-size: 1rem;
    color: var(--card-accent);
    filter: drop-shadow(0 0 6px var(--card-accent));
  }

  .sc-label {
    font-size: 0.58rem;
    font-weight: 900;
    letter-spacing: 0.16em;
    color: var(--cui-text-tertiary);
    font-family: var(--cui-font-mono, monospace);
  }

  .sc-banner {
    position: relative;
    display: flex;
    flex-direction: column;
    justify-content: flex-end;
    padding: 0.75rem 0.9rem;
    gap: 0.5rem;
    flex: 1;
    min-height: 80px;
  }

  .banner-dots {
    position: absolute;
    inset: 0;
    background-image: radial-gradient(var(--cui-primary) 1px, transparent 1px);
    background-size: 6px 6px;
    pointer-events: none;
  }

  .sc-banner::before {
    content: '';
    position: absolute;
    top: 0;
    left: 8%;
    right: 8%;
    height: 1px;
    background: var(--card-accent);
    opacity: 0.25;
  }

  .green-banner {
    background: linear-gradient(
      160deg,
      color-mix(in srgb, var(--cui-success) 20%, transparent) 0%,
      color-mix(in srgb, var(--cui-success) 7%, transparent) 55%,
      transparent 100%
    );
  }

  .sc-loading {
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 1rem;
  }

  .pulse-ring {
    width: 24px;
    height: 24px;
    border: 2px solid color-mix(in srgb, var(--cui-success) 30%, transparent);
    border-top-color: var(--card-accent);
    border-radius: 50%;
    animation: spin 0.8s linear infinite;
  }

  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }

  .health-nodes {
    display: flex;
    justify-content: space-around;
    align-items: center;
    gap: 1rem;
    padding: 0.25rem 0;
  }

  .health-node {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 0.4rem;
    transition: all 0.4s cubic-bezier(0.4, 0, 0.2, 1);
  }

  .health-node:not(.online) {
    filter: grayscale(1);
    opacity: 0.2;
  }

  .node-icon-wrap {
    position: relative;
    width: 36px;
    height: 36px;
    display: flex;
    align-items: center;
    justify-content: center;
  }

  .node-icon-wrap img {
    width: 32px;
    height: 32px;
    object-fit: contain;
    transition: transform 250ms;
  }

  .health-node.online .node-icon-wrap img {
    filter: drop-shadow(0 0 8px color-mix(in srgb, var(--cui-primary) 40%, transparent));
  }

  .health-node:hover .node-icon-wrap img {
    transform: scale(1.1);
  }

  .pulse-dot {
    position: absolute;
    bottom: -2px;
    right: -2px;
    width: 10px;
    height: 10px;
    border-radius: 50%;
    background: var(--cui-danger);
    border: 2px solid var(--cui-glass, rgba(8, 10, 15, 0.8));
    box-shadow: 0 0 5px color-mix(in srgb, var(--cui-danger) 40%, transparent);
  }

  .health-node.online .pulse-dot {
    background: var(--cui-success);
    box-shadow: 0 0 8px color-mix(in srgb, var(--cui-success) 60%, transparent);
    animation: pulse-glow 2s ease-in-out infinite;
  }

  @keyframes pulse-glow {
    0%,
    100% {
      box-shadow: 0 0 4px color-mix(in srgb, var(--cui-success) 30%, transparent);
    }
    50% {
      box-shadow: 0 0 14px color-mix(in srgb, var(--cui-success) 80%, transparent);
    }
  }

  .node-label {
    font-size: 0.55rem;
    font-weight: 900;
    letter-spacing: 0.1em;
    color: var(--cui-danger);
    font-family: var(--cui-font-mono, monospace);
  }

  .health-node.online .node-label {
    color: var(--cui-success);
  }
</style>
