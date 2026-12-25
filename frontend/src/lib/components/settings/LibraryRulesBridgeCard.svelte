<script lang="ts">
  import {
    ArrowRight,
    Layers,
    ListChecks,
    Megaphone,
    Radar,
    SlidersHorizontal,
  } from 'lucide-svelte';
  import { onMount } from 'svelte';
  import { get as getStoreValue } from 'svelte/store';
  import { resolve } from '$app/paths';
  import { Badge } from '@media-set/core-ui';
  import { pageHeader } from '$lib/stores/pageHeader.svelte';
  import { pluginsStore } from '$lib/stores/plugins.svelte';
  import type { SettingsTabId } from './settingsTabs';
  import { isAlertPlugin } from './settingsUxHelpers';

  const activeAlertsCount = $derived(
    pluginsStore.instances.filter((inst) => isAlertPlugin(inst.plugin) && inst.enabled).length,
  );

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

  onMount(() => {
    pluginsStore.start();
    if (!pluginsStore.loaded) {
      void pluginsStore.load().catch(() => {});
    }
  });
</script>

<section class="bento-card bridge-card" aria-labelledby="general-library-bridge">
  <div class="bridge-head bento-head cyan-accent">
    <div class="head-left">
      <Layers size={16} aria-hidden="true" />
      <div>
        <h3 id="general-library-bridge">Media profiles, lists &amp; notifications</h3>
        <p class="card-sub">
          Quick jump to Radarr / Sonarr automation rules, TRaSH presets, watchlists, and alerts.
        </p>
      </div>
    </div>
  </div>

  <div class="bridge-body">
    <div class="bridge-grid">
      <a class="bridge-tile primary-tile" href={resolve('/arr/settings')}>
        <div class="tile-head">
          <span class="tile-icon"><SlidersHorizontal size={18} aria-hidden="true" /></span>
          <strong>Quality profiles &amp; TRaSH Guides</strong>
          <span class="arrow"><ArrowRight size={18} aria-hidden="true" /></span>
        </div>
        <p>
          Choose 4K / 1080p / VietDub quality presets, set Upgrade-Until cutoffs, and apply 1-click
          TRaSH custom-format rules.
        </p>
      </a>

      <a class="bridge-tile" href={resolve('/arr/settings')}>
        <div class="tile-head">
          <span class="tile-icon"><ListChecks size={18} aria-hidden="true" /></span>
          <strong>Watchlists &amp; Library Folders</strong>
          <span class="arrow"><ArrowRight size={18} aria-hidden="true" /></span>
        </div>
        <p>
          Auto-sync TMDB, Trakt, and MDBList watchlists, manage Movie &amp; TV root folders, and
          adopt existing disk files.
        </p>
      </a>

      <a
        class="bridge-tile"
        href={resolve('/settings?tab=integrations' as '/settings')}
        onclick={(event) => jumpToSettingsTab(event, 'integrations')}
      >
        <div class="tile-head">
          <span class="tile-icon"><Megaphone size={18} aria-hidden="true" /></span>
          <strong>Push Alerts &amp; Calendar .ics</strong>
          <Badge variant={activeAlertsCount > 0 ? 'success' : 'grey'} size="xs">
            {activeAlertsCount > 0 ? `${activeAlertsCount} Active` : 'Set Up'}
          </Badge>
        </div>
        <p>
          Send Discord, Telegram, ntfy, or Webhook alerts on Grab / Import / Failure, and copy your
          Apple &amp; Google Calendar feed.
        </p>
      </a>

      <a class="bridge-tile" href={resolve('/arr/wanted')}>
        <div class="tile-head">
          <span class="tile-icon"><Radar size={18} aria-hidden="true" /></span>
          <strong>Library Ops: Wanted &amp; Queue</strong>
          <span class="arrow"><ArrowRight size={18} aria-hidden="true" /></span>
        </div>
        <p>
          Monitor missing episodes, Cutoff Unmet upgrades, active queue holds, import history, and
          blocked releases.
        </p>
      </a>
    </div>
  </div>
</section>

<style>
  .bridge-card {
    display: flex;
    flex-direction: column;
    height: 100%;
    flex: 1;
    min-width: 0;
    min-height: 0;
  }

  .bridge-head {
    padding: var(--cui-space-sm) var(--cui-space-md);
  }

  .head-left {
    display: flex;
    align-items: center;
    gap: var(--cui-space-xs);
    min-width: 0;
  }

  .head-left h3 {
    margin: 0;
    color: var(--cui-text-primary);
    font: 700 var(--cui-text-sm)/1.25 var(--cui-font-heading);
    text-transform: uppercase;
    letter-spacing: 0.05em;
  }

  .card-sub {
    margin: 2px 0 0;
    color: var(--cui-text-secondary);
    font-size: var(--cui-text-xs);
    line-height: 1.35;
  }

  .bridge-body {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: var(--cui-space-sm);
    padding: var(--cui-space-md);
  }

  .bridge-grid {
    display: grid;
    flex: 1;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    grid-auto-rows: 1fr;
    gap: 12px;
  }

  .bridge-tile {
    display: flex;
    flex-direction: column;
    justify-content: flex-start;
    gap: var(--cui-space-xs);
    padding: 14px 16px;
    border: 1px solid var(--cui-line);
    border-radius: 0;
    clip-path: var(--cui-chamfer-xs);
    background: var(--cui-surface-2);
    text-decoration: none;
    transition:
      border-color var(--cui-duration-fast) var(--cui-ease-standard),
      background var(--cui-duration-fast) var(--cui-ease-standard);
  }

  .bridge-tile.primary-tile {
    background: color-mix(in srgb, var(--cui-primary) 6%, var(--cui-surface-2));
  }

  .bridge-tile:hover {
    border-color: color-mix(in srgb, var(--cui-primary) 45%, var(--cui-line));
    background: var(--cui-surface-hover);
  }

  .bridge-tile:focus-visible {
    outline: var(--cui-focus-ring);
    outline-offset: -2px;
  }

  .tile-head {
    display: flex;
    align-items: center;
    gap: var(--cui-space-xs);
    min-width: 0;
  }

  .tile-icon {
    display: inline-grid;
    place-items: center;
    font-size: var(--cui-text-base);
    color: var(--cui-primary);
    flex-shrink: 0;
  }

  .tile-head strong {
    flex: 1;
    min-width: 0;
    color: var(--cui-text-primary);
    font-family: var(--cui-font-heading);
    font-size: var(--cui-text-sm);
    line-height: 1.25;
  }

  .arrow {
    display: inline-grid;
    place-items: center;
    font-size: var(--cui-text-base);
    color: var(--cui-text-tertiary);
    flex-shrink: 0;
    transition:
      color var(--cui-duration-fast) var(--cui-ease-standard),
      transform var(--cui-duration-fast) var(--cui-ease-standard);
  }

  .bridge-tile:hover .arrow {
    color: var(--cui-primary);
    transform: translateX(3px);
  }

  .bridge-tile p {
    margin: 0;
    color: var(--cui-text-secondary);
    font-size: var(--cui-text-xs);
    line-height: 1.42;
  }

  @media (max-width: 640px) {
    .bridge-grid {
      grid-template-columns: 1fr;
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .bridge-tile,
    .arrow {
      transition: none;
    }

    .bridge-tile:hover .arrow {
      transform: none;
    }
  }
</style>
