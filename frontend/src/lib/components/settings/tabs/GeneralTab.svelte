<script lang="ts">
  /**
   * Settings · General Tab (`GeneralTab.svelte`).
   * Organized into 3 clear Functional Clusters of concise Status & Bridge Tiles:
   *   1. System Health & Runtime (System Doctor + Runtime / Live Socket / Setup)
   *   2. Metadata & Host Security (TMDB, TheTVDB, Auth & SSO, Header API Key)
   *   3. Automation & Library Rules Shortcuts (Profiles, Watchlists, Alerts, Storage)
   */
  import { resolve } from '$app/paths';
  import { Badge, Button } from '@media-set/core-ui';
  import LibraryRulesBridgeCard from '$lib/components/settings/LibraryRulesBridgeCard.svelte';
  import MediaMetadataCard from '$lib/components/settings/MediaMetadataCard.svelte';
  import SecurityAccessCard from '$lib/components/settings/SecurityAccessCard.svelte';
  import SystemDoctorPanel from '$lib/components/settings/SystemDoctorPanel.svelte';
  import type { AuthConfigResponse } from '$lib/api/generated/AuthConfigResponse';
  import {
    isRealtimeConnected,
    realtimeConnectionIndicator,
    type MetadataProvider,
    type StorageStatus,
    type SystemHealth,
  } from '$lib/stores/system';

  interface Props {
    metadataProviders: MetadataProvider[];
    storageStatus: StorageStatus | null;
    systemHealth: SystemHealth | null;
    initialAuthConfig?: AuthConfigResponse | null;
    initialApiKeySet?: boolean | null;
    onRefresh?: () => Promise<void> | void;
  }

  let {
    metadataProviders,
    storageStatus,
    systemHealth,
    initialAuthConfig = null,
    initialApiKeySet = null,
    onRefresh,
  }: Props = $props();
</script>

<div class="general-clusters">
  <!-- CLUSTER 1: System Health & Runtime -->
  <section class="settings-cluster" aria-labelledby="gen-cluster-health">
    <header class="cluster-head">
      <h2 id="gen-cluster-health">System Health &amp; Runtime</h2>
      <span class="cluster-sub">
        Preflight hardlink/database probes, live WebSocket stream, and onboarding tools
      </span>
    </header>

    <div class="two-col-grid">
      <SystemDoctorPanel />

      <article class="runtime-tile" aria-labelledby="general-runtime">
        <div class="tile-head">
          <div class="head-lead">
            <span class="material-icons" aria-hidden="true">monitor_heart</span>
            <h3 id="general-runtime">RUNTIME &amp; ONBOARDING</h3>
          </div>
          <Badge
            variant={systemHealth?.status === 'ok' ? 'success' : 'danger'}
            size="xs"
            noDot={false}
          >
            {systemHealth?.status === 'ok' ? 'Online' : 'Unavailable'}
          </Badge>
        </div>

        <div class="runtime-body">
          <div class="runtime-kv-grid">
            <div class="kv-cell">
              <small>BUILD VERSION</small>
              <b class="mono">{systemHealth?.version || 'Unknown'}</b>
            </div>
            <div class="kv-cell">
              <small>LIVE SOCKET (<code>/api/ws</code>)</small>
              <Badge variant={$isRealtimeConnected ? 'success' : 'warning'} size="xs" noDot={false}>
                {$realtimeConnectionIndicator.text}
              </Badge>
            </div>
          </div>

          <p class="runtime-note">
            Re-run guided onboarding or import legacy Sonarr / Radarr libraries and existing disk
            folders any time.
          </p>
        </div>

        <div class="tile-foot">
          {#if onRefresh}
            <Button
              size="sm"
              variant="ghost"
              icon="sync"
              onclick={() => {
                void onRefresh();
              }}
            >
              Sync All
            </Button>
          {/if}
          <div class="foot-links">
            <Button
              size="sm"
              variant="ghost"
              icon="bolt"
              href={resolve('/setup?reconfigure=1' as '/setup')}
            >
              Setup Wizard
            </Button>
            <Button
              size="sm"
              variant="secondary"
              icon="sync_alt"
              href={resolve('/settings?tab=migration' as '/settings')}
            >
              Migrate from Arr Suite
            </Button>
          </div>
        </div>
      </article>
    </div>
  </section>

  <!-- CLUSTER 2: Metadata & Host Security -->
  <section class="settings-cluster" aria-labelledby="gen-cluster-security">
    <header class="cluster-head">
      <h2 id="gen-cluster-security">Metadata &amp; Host Security</h2>
      <span class="cluster-sub">
        Click any provider or security tile to configure API keys, passwords, or SSO diagnostics
      </span>
    </header>

    <div class="cluster-stack">
      <MediaMetadataCard {metadataProviders} />
      <SecurityAccessCard {initialAuthConfig} {initialApiKeySet} />
    </div>
  </section>

  <!-- CLUSTER 3: Automation & Library Shortcuts -->
  <section class="settings-cluster" aria-labelledby="gen-cluster-automation">
    <header class="cluster-head">
      <h2 id="gen-cluster-automation">Library Rules, Profiles &amp; Storage</h2>
      <span class="cluster-sub">
        Direct bridges to embedded Radarr / Sonarr profiles, TRaSH sync, watchlists, and alerts
      </span>
    </header>

    <LibraryRulesBridgeCard {storageStatus} />
  </section>
</div>

<style>
  .general-clusters {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-lg);
    max-width: 1280px;
    width: 100%;
    margin: 0 auto;
    padding-bottom: var(--cui-space-xl);
  }

  .settings-cluster {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-sm);
  }

  .cluster-head {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: var(--cui-space-xs) var(--cui-space-md);
    padding-bottom: 6px;
    border-bottom: 1px solid var(--cui-glass-border);
  }

  .cluster-head h2 {
    margin: 0;
    font-family: var(--cui-font-heading);
    font-size: 1.05rem;
    color: var(--cui-text-primary);
  }

  .cluster-sub {
    font-size: var(--cui-text-xs);
    color: var(--cui-text-tertiary);
  }

  .two-col-grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: var(--cui-space-sm);
  }

  .cluster-stack {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-sm);
  }

  .runtime-tile {
    display: flex;
    flex-direction: column;
    justify-content: space-between;
    min-width: 0;
    border-radius: var(--cui-radius-card, 12px);
    border: 1px solid color-mix(in srgb, var(--cui-primary) 24%, var(--cui-glass-border));
    background: var(--cui-glass);
    box-shadow: var(--cui-shadow-glass);
    overflow: hidden;
  }

  .tile-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 0.5rem;
    padding: 0.75rem 1rem;
    border-bottom: 1px solid var(--cui-glass-border);
    background: linear-gradient(
      90deg,
      color-mix(in srgb, var(--cui-primary) 10%, transparent),
      transparent 75%
    );
  }

  .head-lead {
    display: flex;
    align-items: center;
    gap: 0.45rem;
  }

  .head-lead .material-icons {
    color: var(--cui-primary);
    font-size: 1.1rem;
  }

  .head-lead h3 {
    margin: 0;
    font: 800 0.75rem/1.2 var(--cui-font-heading);
    letter-spacing: 0.08em;
    color: var(--cui-text-primary);
  }

  .runtime-body {
    flex: 1;
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-xs);
    padding: 0.85rem 1rem;
  }

  .runtime-kv-grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: var(--cui-space-xs);
  }

  .kv-cell {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 4px;
    padding: 0.55rem 0.7rem;
    border-radius: var(--cui-radius-control, 8px);
    background: var(--cui-surface-2);
    border: 1px solid var(--cui-glass-border);
  }

  .kv-cell small {
    font: 800 0.62rem/1.2 var(--cui-font-mono);
    letter-spacing: 0.06em;
    color: var(--cui-text-tertiary);
  }

  .kv-cell code {
    color: var(--cui-primary);
    font-family: var(--cui-font-mono);
  }

  .mono {
    font-family: var(--cui-font-mono);
    font-size: 0.82rem;
    color: var(--cui-primary);
    font-variant-numeric: tabular-nums;
  }

  .runtime-note {
    margin: 0;
    font-size: 0.74rem;
    line-height: 1.45;
    color: var(--cui-text-secondary);
  }

  .tile-foot {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: var(--cui-space-xs);
    padding: 0.65rem 1rem;
    border-top: 1px solid var(--cui-glass-border);
    background: color-mix(in srgb, var(--cui-surface-1) 65%, transparent);
  }

  .foot-links {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: var(--cui-space-xs);
  }

  @media (max-width: 900px) {
    .two-col-grid {
      grid-template-columns: 1fr;
    }
  }
</style>
