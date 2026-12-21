<script lang="ts">
  import {
    ArrowRight,
    CircleAlert,
    FolderOpen,
    HardDrive,
    Layers,
    ListChecks,
    Lock,
    Megaphone,
    Radar,
    SlidersHorizontal,
  } from 'lucide-svelte';
  import { onMount } from 'svelte';
  import { get as getStoreValue } from 'svelte/store';
  import { resolve } from '$app/paths';
  import { Badge } from '@media-set/core-ui';
  import { formatDiskSize } from '$lib/stores/arr';
  import { pageHeader } from '$lib/stores/pageHeader.svelte';
  import { pluginsStore } from '$lib/stores/plugins.svelte';
  import type { StorageStatus } from '$lib/stores/system';
  import type { SettingsTabId } from './settingsTabs';
  import { isAlertPlugin } from './settingsUxHelpers';

  interface Props {
    storageStatus: StorageStatus | null;
  }

  let { storageStatus }: Props = $props();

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

<section class="bridge-card" aria-labelledby="general-library-bridge">
  <div class="bridge-head">
    <div class="head-left">
      <Layers size={16} aria-hidden="true" />
      <div>
        <h3 id="general-library-bridge">MEDIA PROFILES, LISTS &amp; NOTIFICATIONS</h3>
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
          <strong>Quality Profiles &amp; TRaSH Guides</strong>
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

    <div class="storage-strip" aria-label="Mounted library storage capacity">
      {#if storageStatus}
        <div class="storage-top">
          <div class="storage-copy">
            {#if !storageStatus.mounted}<CircleAlert
                size={18}
                aria-hidden="true"
              />{:else if storageStatus.read_only}<Lock
                size={18}
                aria-hidden="true"
              />{:else}<HardDrive size={18} aria-hidden="true" />{/if}
            <div class="storage-paths">
              <b>{storageStatus.message || 'Library root mounted'}</b>
              <small class="mono" title={storageStatus.path || 'Not mounted'}>
                {storageStatus.path || 'Not mounted'}
              </small>
            </div>
          </div>
          <div class="storage-nums mono">
            <strong>{formatDiskSize(storageStatus.available_bytes || 0)} free</strong>
            <span>/ {formatDiskSize(storageStatus.total_bytes || 0)}</span>
          </div>
        </div>
        <div
          class="storage-meter"
          role="progressbar"
          aria-label="Storage used"
          aria-valuemin={0}
          aria-valuemax={100}
          aria-valuenow={storageStatus.used_percent || 0}
        >
          <span style={`width:${storageStatus.used_percent || 0}%`}></span>
        </div>
      {:else}
        <div class="storage-empty">
          <FolderOpen size={16} aria-hidden="true" />
          <div class="storage-empty-copy">
            <b>No Movie or TV library folders configured yet</b>
            <span>Add your `/media/movies` and `/media/tv` root folders in Media Profiles.</span>
          </div>
          <a class="storage-cta" href={resolve('/arr/settings')}>Configure Folders</a>
        </div>
      {/if}
    </div>
  </div>
</section>

<style>
  .bridge-card {
    overflow: hidden;
    border-radius: var(--cui-radius-card);
    display: flex;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-surface-1);
  }

  .bridge-head {
    padding: var(--cui-space-sm) var(--cui-space-md);
    background: var(--cui-surface-2);
  }

  .head-left {
    display: flex;
    align-items: center;
    gap: 0.55rem;
    min-width: 0;
  }

  .head-left h3 {
    margin: 0;
    color: var(--cui-text-primary);
    font: 600 var(--cui-text-sm)/1.3 var(--cui-font-heading);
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
    gap: 0.75rem;
    padding: var(--cui-space-md);
  }

  .bridge-grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 0.65rem;
  }

  .bridge-tile {
    display: flex;
    flex-direction: column;
    gap: 0.35rem;
    padding: 0.75rem 0.85rem;
    border-radius: var(--cui-radius-sm);
    background: var(--cui-surface-hover);
    text-decoration: none;
    transition:
      border-color var(--cui-duration-fast) var(--cui-ease-standard),
      background var(--cui-duration-fast) var(--cui-ease-standard);
  }

  .bridge-tile.primary-tile {
    background: color-mix(in srgb, var(--cui-primary) 6%, var(--cui-surface-2));
  }

  .bridge-tile:hover {
    background: var(--cui-surface-active);
  }

  .tile-head {
    display: flex;
    align-items: center;
    gap: 0.45rem;
    min-width: 0;
  }

  .tile-icon {
    font-size: 1.05rem;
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
    font-size: 0.95rem;
    color: var(--cui-text-tertiary);
    flex-shrink: 0;
  }

  .bridge-tile:hover .arrow {
    color: var(--cui-primary);
  }

  .bridge-tile p {
    margin: 0;
    color: var(--cui-text-secondary);
    font-size: var(--cui-text-xs);
    line-height: 1.42;
  }

  .storage-strip {
    margin-top: auto;
    padding: 0.7rem 0.85rem;
    border-radius: var(--cui-radius-control, 8px);
    border: 1px solid color-mix(in srgb, var(--cui-primary) 20%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-primary) 4%, var(--cui-surface-1));
    display: flex;
    flex-direction: column;
    gap: 0.45rem;
  }

  .storage-top {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 0.5rem;
    min-width: 0;
  }

  .storage-copy {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    min-width: 0;
    flex: 1;
  }

  .storage-copy :global(svg) {
    color: var(--cui-primary);
    font-size: 1.2rem;
    flex-shrink: 0;
  }

  .storage-paths {
    min-width: 0;
  }

  .storage-paths b {
    display: block;
    font-size: 0.78rem;
    color: var(--cui-text-primary);
  }

  .storage-paths small {
    display: block;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: var(--cui-text-xs);
    color: var(--cui-text-tertiary);
  }

  .storage-nums {
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
    white-space: nowrap;
  }

  .storage-nums strong {
    color: var(--cui-primary);
  }

  .storage-meter {
    height: 6px;
    border-radius: var(--cui-radius-full);
    background: var(--cui-surface-hover);
    overflow: hidden;
  }

  .storage-meter span {
    display: block;
    height: 100%;
    background: var(--cui-primary);
  }

  .storage-empty {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 0.55rem;
  }

  .storage-empty :global(svg) {
    color: var(--cui-primary);
    font-size: 1.25rem;
  }

  .storage-empty-copy {
    flex: 1;
    min-width: 180px;
  }

  .storage-empty-copy b {
    display: block;
    font-size: 0.78rem;
    color: var(--cui-text-primary);
  }

  .storage-empty-copy span {
    display: block;
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
  }

  .storage-cta {
    display: inline-flex;
    align-items: center;
    min-height: 32px;
    padding: 0 0.7rem;
    border-radius: var(--cui-radius-control, 8px);
    border: 1px solid color-mix(in srgb, var(--cui-primary) 38%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-primary) 10%, var(--cui-surface-0));
    color: var(--cui-primary);
    font: 700 var(--cui-text-xs)/1 var(--cui-font-mono);
    text-decoration: none;
  }

  .storage-cta:hover {
    border-color: var(--cui-primary);
  }

  .mono {
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
  }

  @media (max-width: 640px) {
    .bridge-grid {
      grid-template-columns: 1fr;
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .bridge-tile {
      transition: none;
    }
  }
</style>
