<script lang="ts">
  import { resolve } from '$app/paths';
  import { get as getStoreValue } from 'svelte/store';
  import { Badge, Button } from '@media-set/core-ui';
  import { pageHeader } from '$lib/stores/pageHeader.svelte';
  import { ui } from '$lib/stores/ui.svelte';
  import type { SettingsTabId } from '$lib/components/settings/settingsTabs';

  interface Props {
    torboxActive?: boolean;
    fshareActiveCount?: number;
    stremioAddonCount?: number;
    httpUnrestrictCount?: number;
    configuredSegments?: number;
  }

  let {
    torboxActive = false,
    fshareActiveCount = 0,
    stremioAddonCount = 0,
    httpUnrestrictCount = 0,
    configuredSegments = 4,
  }: Props = $props();

  const hubStatus = $derived.by(() => {
    if (torboxActive && stremioAddonCount > 0) {
      return { text: 'TORBOX + STREMIO DEBRID READY', variant: 'success' as const };
    }
    if (torboxActive) {
      return { text: 'TORBOX INSTANT CACHE READY', variant: 'success' as const };
    }
    if (stremioAddonCount > 0 || httpUnrestrictCount > 0) {
      return { text: 'MULTI-DEBRID BRIDGES ACTIVE', variant: 'primary' as const };
    }
    return { text: 'READY TO CONNECT DEBRID', variant: 'warning' as const };
  });

  function jumpToSettingsTab(event: MouseEvent, targetTab: SettingsTabId) {
    if (
      event.defaultPrevented ||
      event.button !== 0 ||
      event.metaKey ||
      event.ctrlKey ||
      event.shiftKey ||
      event.altKey
    ) {
      return;
    }
    const currentHeader = getStoreValue(pageHeader);
    if (currentHeader?.kind === 'tabs' && currentHeader.tabs.some((tab) => tab.id === targetTab)) {
      event.preventDefault();
      currentHeader.onSelect(targetTab);
    }
  }
</script>

<section class="debrid-hub-card" aria-labelledby="debrid-control-hub-heading">
  <div class="hub-halftone" aria-hidden="true"></div>

  <header class="hub-header">
    <div class="hub-title-cluster">
      <div class="hub-title-row">
        <span class="material-icons hub-icon" aria-hidden="true">hub</span>
        <h2 id="debrid-control-hub-heading">
          DEBRID CONTROL HUB &amp; MULTI-PROVIDER PRIORITY CHAIN
        </h2>
        <Badge variant={hubStatus.variant} size="xs" noDot={false} text={hubStatus.text} />
      </div>
      <p class="hub-subtitle">
        Flasharr prioritizes instant HTTPS transfers over peer swarms and parses DebridUI-style
        stream cache badges (<code>TB+</code>, <code>RD+</code>, <code>AD+</code>,
        <code>PM+</code>, <code>DL+</code>, <code>⚡ Instant</code>) across Search and Smart Search.
      </p>
    </div>

    <div class="hub-quick-actions">
      <Button
        class="quick-resolve-btn"
        variant="primary"
        icon="bolt"
        onclick={() => ui.openAddDownload()}
      >
        Resolve Magnet / Link
      </Button>
      <a
        class="hub-jump-link"
        href={resolve('/settings?tab=sources' as '/settings')}
        onclick={(event) => jumpToSettingsTab(event, 'sources')}
      >
        <span class="material-icons" aria-hidden="true">extension</span>
        <span>Stremio Addons</span>
        <b>{stremioAddonCount}</b>
        <span class="material-icons jump-arrow" aria-hidden="true">arrow_forward</span>
      </a>
      <a
        class="hub-jump-link"
        href={resolve('/settings?tab=integrations' as '/settings')}
        onclick={(event) => jumpToSettingsTab(event, 'integrations')}
      >
        <span class="material-icons" aria-hidden="true">link</span>
        <span>Debrid Unrestrict</span>
        <b>{httpUnrestrictCount}</b>
        <span class="material-icons jump-arrow" aria-hidden="true">arrow_forward</span>
      </a>
    </div>
  </header>

  <!-- Flasharr 4-Stage Acquisition Priority Chain -->
  <div class="priority-chain" role="list" aria-label="Flasharr acquisition priority chain">
    <div class="chain-stage" class:stage-ready={fshareActiveCount > 0} role="listitem">
      <div class="stage-top">
        <span class="stage-num">01</span>
        <strong class="stage-name">Fshare VIP Direct</strong>
        <span class="stage-state" class:live={fshareActiveCount > 0}>
          {fshareActiveCount > 0 ? `${fshareActiveCount} VIP` : 'OPTIONAL'}
        </span>
      </div>
      <p>Vietnamese direct VIP file &amp; folder hosting via {configuredSegments} HTTP workers.</p>
    </div>

    <div
      class="chain-stage debrid-stage"
      class:stage-ready={torboxActive || stremioAddonCount > 0}
      role="listitem"
    >
      <div class="stage-top">
        <span class="stage-num">02</span>
        <strong class="stage-name">Debrid Instant Cache</strong>
        <span class="stage-state" class:live={torboxActive || stremioAddonCount > 0}>
          {torboxActive || stremioAddonCount > 0 ? '⚡ ACTIVE' : 'STANDBY'}
        </span>
      </div>
      <p>
        Zero-wait cached magnets &amp; Stremio Debrid streams resolved straight to HTTPS segments.
      </p>
    </div>

    <div class="chain-stage stage-ready" role="listitem">
      <div class="stage-top">
        <span class="stage-num">03</span>
        <strong class="stage-name">Direct HTTP / Unrestrict</strong>
        <span class="stage-state live">
          {httpUnrestrictCount > 0 ? `${httpUnrestrictCount} BRIDGE` : `${configuredSegments} SEG`}
        </span>
      </div>
      <p>
        <code>HTTP Range</code> byte-splitting &amp; <code>/unrestrict/link</code> Bearer debrid bridges.
      </p>
    </div>

    <div class="chain-stage stage-ready" role="listitem">
      <div class="stage-top">
        <span class="stage-num">04</span>
        <strong class="stage-name">BitTorrent Swarm</strong>
        <span class="stage-state">FALLBACK</span>
      </div>
      <p>
        Embedded native P2P engine with ratio/time lifecycle when no cached host holds the file.
      </p>
    </div>
  </div>

  <!-- Multi-Debrid Ecosystem Guidance -->
  <div class="ecosystem-grid" aria-label="Multi-Debrid ecosystem integration guide">
    <article class="eco-tile native-tile">
      <div class="eco-head">
        <span class="material-icons" aria-hidden="true">flash_on</span>
        <h3>TorBox Native Cloud</h3>
        <span class="eco-tag">TB+</span>
      </div>
      <p>
        Connect your TorBox API key above for live info-hash cache probes on <code>/search</code>,
        1-click magnet queueing, and server-side HTTPS link resolution.
      </p>
    </article>

    <article class="eco-tile">
      <div class="eco-head">
        <span class="material-icons" aria-hidden="true">layers</span>
        <h3>Real-Debrid · AllDebrid · Premiumize</h3>
        <span class="eco-tag">RD+ · AD+ · PM+</span>
      </div>
      <p>
        Install Debrid-configured Stremio addons (<strong>Torrentio</strong>,
        <strong>Comet</strong>, <strong>MediaFusion</strong>, <strong>Jackettio</strong>) in
        <strong>Sources</strong> or pair an <code>/unrestrict/link</code> Bearer endpoint in
        <strong>Integrations</strong>.
      </p>
    </article>

    <article class="eco-tile">
      <div class="eco-head">
        <span class="material-icons" aria-hidden="true">swap_horiz</span>
        <h3>StremThru · Debrid-Link · EasyDebrid</h3>
        <span class="eco-tag">⚡+ · DL+ · ED+</span>
      </div>
      <p>
        Multi-debrid wrap &amp; Torz endpoints surface instant-cached streams and clean HDR / Atmos
        / Vietnamese release tags automatically across Flasharr.
      </p>
    </article>
  </div>
</section>

<style>
  .debrid-hub-card {
    position: relative;
    isolation: isolate;
    overflow: hidden;
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-md);
    padding: var(--cui-space-lg);
    border: 1px solid color-mix(in srgb, var(--cui-secondary) 30%, var(--cui-glass-border));
    border-radius: var(--cui-radius-card, 12px);
    background: linear-gradient(
      130deg,
      color-mix(in srgb, var(--cui-secondary) 7%, var(--cui-surface-2)) 0%,
      var(--cui-surface-1) 70%
    );
    box-shadow: var(--cui-shadow-glass);
  }

  .hub-halftone {
    position: absolute;
    z-index: -1;
    inset: 0;
    pointer-events: none;
    background-image: radial-gradient(circle, var(--cui-secondary) 1px, transparent 1px);
    background-size: 8px 8px;
    opacity: 0.035;
    mask-image: linear-gradient(to left, var(--cui-surface-0) 0%, transparent 62%);
    -webkit-mask-image: linear-gradient(to left, var(--cui-surface-0) 0%, transparent 62%);
  }

  .hub-header {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-start;
    justify-content: space-between;
    gap: var(--cui-space-md);
  }

  .hub-title-cluster {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-xs);
    flex: 1 1 460px;
    min-width: 0;
  }

  .hub-title-row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--cui-space-xs);
  }

  .hub-icon {
    color: var(--cui-secondary);
    font-size: 1.2rem;
  }

  .hub-title-row h2 {
    margin: 0;
    color: var(--cui-text-primary);
    font: 800 0.78rem/1.3 var(--cui-font-mono);
    letter-spacing: 0.08em;
  }

  .hub-subtitle {
    margin: 0;
    max-width: 72ch;
    color: var(--cui-text-secondary);
    font-size: 0.8rem;
    line-height: 1.5;
    text-wrap: pretty;
  }

  .hub-subtitle code,
  .chain-stage code,
  .eco-tile code {
    padding: 0.08rem 0.34rem;
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-sm, 6px);
    background: var(--cui-input-bg);
    color: var(--cui-primary);
    font-family: var(--cui-font-mono);
    font-size: 0.72rem;
  }

  .hub-quick-actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--cui-space-xs);
  }

  :global(.quick-resolve-btn.flasharr-btn) {
    min-height: 40px;
    font-size: 0.76rem;
    font-weight: 800;
  }

  .hub-jump-link {
    min-height: 40px;
    padding: 0 0.75rem;
    display: inline-flex;
    align-items: center;
    gap: 0.4rem;
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-control, 8px);
    background: var(--cui-surface-0);
    color: var(--cui-text-primary);
    text-decoration: none;
    font: 700 0.72rem/1 var(--cui-font-mono);
    letter-spacing: 0.04em;
    transition:
      border-color var(--cui-duration-fast) var(--cui-ease-standard),
      background var(--cui-duration-fast) var(--cui-ease-standard),
      color var(--cui-duration-fast) var(--cui-ease-standard);
  }

  .hub-jump-link .material-icons {
    font-size: 0.98rem;
    color: var(--cui-primary);
  }

  .hub-jump-link b {
    padding: 0.14rem 0.38rem;
    border-radius: var(--cui-radius-sm, 6px);
    background: color-mix(in srgb, var(--cui-primary) 14%, var(--cui-surface-2));
    color: var(--cui-primary);
    font-size: 0.66rem;
    font-variant-numeric: tabular-nums;
  }

  .hub-jump-link .jump-arrow {
    font-size: 0.88rem;
    color: var(--cui-text-tertiary);
  }

  .hub-jump-link:hover {
    border-color: color-mix(in srgb, var(--cui-primary) 48%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-primary) 9%, var(--cui-surface-1));
    color: var(--cui-primary);
  }

  .hub-jump-link:focus-visible {
    outline: 2px solid var(--cui-primary);
    outline-offset: 2px;
  }

  .priority-chain {
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    gap: var(--cui-space-xs);
  }

  .chain-stage {
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 0.32rem;
    padding: 0.65rem 0.75rem;
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-md);
    background: color-mix(in srgb, var(--cui-surface-0) 76%, transparent);
  }

  .chain-stage.stage-ready {
    border-color: color-mix(in srgb, var(--cui-primary) 26%, var(--cui-glass-border));
  }

  .chain-stage.debrid-stage.stage-ready {
    border-color: color-mix(in srgb, var(--cui-secondary) 38%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-secondary) 6%, var(--cui-surface-0));
  }

  .stage-top {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.35rem;
  }

  .stage-num {
    padding: 0.1rem 0.35rem;
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-sm, 6px);
    background: var(--cui-surface-2);
    color: var(--cui-primary);
    font: 800 0.62rem/1.2 var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
  }

  .stage-name {
    color: var(--cui-text-primary);
    font-family: var(--cui-font-heading);
    font-size: 0.8rem;
    font-weight: 700;
  }

  .stage-state {
    margin-left: auto;
    color: var(--cui-text-tertiary);
    font: 800 0.6rem/1.2 var(--cui-font-mono);
    letter-spacing: 0.06em;
    font-variant-numeric: tabular-nums;
  }

  .stage-state.live {
    color: var(--cui-secondary);
  }

  .chain-stage p {
    margin: 0;
    color: var(--cui-text-secondary);
    font-size: 0.74rem;
    line-height: 1.4;
  }

  .ecosystem-grid {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: var(--cui-space-xs);
  }

  .eco-tile {
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 0.35rem;
    padding: 0.7rem 0.85rem;
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-md);
    background: var(--cui-surface-1);
  }

  .eco-tile.native-tile {
    border-color: color-mix(in srgb, var(--cui-secondary) 28%, var(--cui-glass-border));
  }

  .eco-head {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.4rem;
  }

  .eco-head .material-icons {
    font-size: 1rem;
    color: var(--cui-secondary);
  }

  .eco-head h3 {
    margin: 0;
    color: var(--cui-text-primary);
    font-family: var(--cui-font-heading);
    font-size: 0.82rem;
    font-weight: 700;
  }

  .eco-tag {
    margin-left: auto;
    padding: 0.14rem 0.42rem;
    border: 1px solid color-mix(in srgb, var(--cui-secondary) 32%, var(--cui-glass-border));
    border-radius: var(--cui-radius-sm, 6px);
    background: color-mix(in srgb, var(--cui-secondary) 10%, var(--cui-surface-0));
    color: var(--cui-secondary);
    font: 800 0.62rem/1.2 var(--cui-font-mono);
    letter-spacing: 0.04em;
  }

  .eco-tile p {
    margin: 0;
    color: var(--cui-text-secondary);
    font-size: 0.75rem;
    line-height: 1.45;
  }

  .eco-tile strong {
    color: var(--cui-text-primary);
  }

  @media (max-width: 1080px) {
    .priority-chain {
      grid-template-columns: repeat(2, minmax(0, 1fr));
    }

    .ecosystem-grid {
      grid-template-columns: 1fr;
    }
  }

  @media (max-width: 640px) {
    .debrid-hub-card {
      padding: var(--cui-space-md);
    }

    .priority-chain {
      grid-template-columns: 1fr;
    }

    .hub-quick-actions {
      width: 100%;
    }

    .hub-jump-link {
      flex: 1 1 auto;
      min-height: var(--cui-touch-min);
      justify-content: space-between;
    }
  }
</style>
