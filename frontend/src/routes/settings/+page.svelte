<script lang="ts">
  import { onMount } from 'svelte';
  import { page } from '$app/stores';
  import { get as getStoreValue } from 'svelte/store';
  import { Badge, Button } from '@media-set/core-ui';
  import { get as apiGet } from '$lib/api/client';
  import type { ApiKeyStatusResponse } from '$lib/api/generated/ApiKeyStatusResponse';
  import type { AuthConfigResponse } from '$lib/api/generated/AuthConfigResponse';
  import type { DiskSpaceListDto } from '$lib/api/generated/DiskSpaceListDto';
  import {
    systemStore,
    systemLogs,
    systemActivity,
    downloadSettings,
    integrationStatus,
    metadataProviders,
    storageStatus,
    systemHealth,
    folderSourceUrl,
    importedFolderSources,
    torboxSettings,
    torboxProfile,
    realtimeConnectionIndicator,
    isRealtimeConnected,
    type ActivityEvent,
    type LogEntry,
    type StorageStatus,
    type TorBoxProfile,
    type TorBoxSettings,
  } from '$lib/stores/system';
  import { accountStore } from '$lib/stores/account.svelte';
  import { fetchLibraryOverview, type LibraryOverview } from '$lib/stores/arr';
  import SettingsMobileTabs from '$lib/components/settings/SettingsMobileTabs.svelte';
  import { SETTINGS_TABS, type SettingsTabId } from '$lib/components/settings/settingsTabs';
  import { pageHeader } from '$lib/stores/pageHeader.svelte';
  import GeneralTab from '$lib/components/settings/tabs/GeneralTab.svelte';
  import AccountsTab from '$lib/components/settings/tabs/AccountsTab.svelte';
  import DownloadTab from '$lib/components/settings/tabs/DownloadTab.svelte';
  import IntegrationsTab from '$lib/components/settings/tabs/IntegrationsTab.svelte';
  import MigrationTab from '$lib/components/settings/tabs/MigrationTab.svelte';
  import SourcesTab from '$lib/components/settings/tabs/SourcesTab.svelte';
  import LogsTab from '$lib/components/settings/tabs/LogsTab.svelte';

  // ── Tabs (?tab= query parameter, General is the default) ──
  let logCategory = $state<'services' | 'system'>('services');
  let activeTab = $state<SettingsTabId>(
    SETTINGS_TABS.some((tab) => tab.id === $page.url.searchParams.get('tab'))
      ? ($page.url.searchParams.get('tab') as SettingsTabId)
      : 'general',
  );

  function selectTab(tab: SettingsTabId) {
    activeTab = tab;
    const url = new URL(window.location.href);
    if (tab === 'general') url.searchParams.delete('tab');
    else url.searchParams.set('tab', tab);
    history.replaceState(null, '', url);
  }

  // ── Global load & manual refresh state ──
  let loaded = $state(false);
  let refreshing = $state(false);
  let loadError = $state('');

  // ── Data passed to tabs ──
  let libraryOverview = $state<LibraryOverview | null>(null);
  let indexerApiKey = $state('');
  let torboxConfig = $state<TorBoxSettings | null>(null);
  let torboxAccountProfile = $state<TorBoxProfile | null>(null);
  let authConfig = $state<AuthConfigResponse | null>(null);
  let apiKeySet = $state<boolean | null>(null);
  let resolvedStorageStatus = $state<StorageStatus | null>(null);
  let logs = $state<LogEntry[]>([]);
  let activities = $state<ActivityEvent[]>([]);

  // ── Download initial values ──
  let initialDownloadDir = $state('');
  let initialConcurrency = $state(3);
  let initialSegments = $state(4);
  let initialReassign = $state(512);
  let initialAutoSpeedUp = $state(false);

  // ── TorBox account loading ──
  async function loadTorBoxAccount() {
    await systemStore.fetchTorBoxSettings();
    const settings = getStoreValue(torboxSettings);
    torboxConfig = settings;
    torboxAccountProfile = getStoreValue(torboxProfile);
  }

  async function reloadAccounts() {
    await Promise.allSettled([accountStore.load(), loadTorBoxAccount()]);
  }

  async function loadAuthSecurity() {
    const [cfgResult, keyResult] = await Promise.allSettled([
      apiGet<AuthConfigResponse>('/api/auth/config'),
      apiGet<ApiKeyStatusResponse>('/api/auth/api-key'),
    ]);
    if (cfgResult.status === 'fulfilled') {
      authConfig = cfgResult.value;
    }
    if (keyResult.status === 'fulfilled') {
      apiKeySet = keyResult.value.is_set;
    }
  }

  async function loadMountedDiskSpace() {
    try {
      const diskList = await apiGet<DiskSpaceListDto>('/api/arr/disk-space');
      const items = diskList.items ?? [];
      if (items.length === 0) {
        await systemStore.fetchStorageStatus();
        resolvedStorageStatus = getStoreValue(storageStatus);
        return;
      }
      const totalBytes = items.reduce((sum, item) => sum + Math.max(0, item.total_space), 0);
      const availableBytes = items.reduce((sum, item) => sum + Math.max(0, item.free_space), 0);
      const usedBytes = Math.max(0, totalBytes - availableBytes);
      const usedPercent =
        totalBytes > 0 ? Math.min(100, Math.round((usedBytes / totalBytes) * 100)) : 0;
      resolvedStorageStatus = {
        path: items.map((item) => item.path).join(' · '),
        mounted: true,
        read_only: false,
        total_bytes: totalBytes,
        available_bytes: availableBytes,
        used_bytes: usedBytes,
        used_percent: usedPercent,
        message:
          items.length === 1
            ? 'Embedded library root mounted'
            : `${items.length} embedded library roots mounted`,
      };
    } catch {
      resolvedStorageStatus = getStoreValue(storageStatus);
    }
  }

  // ── Loading (zero legacy Newznab/SABnzbd loopback blockers, zero background timers) ──
  async function loadSettings(preserveView = false) {
    if (preserveView && loaded) {
      refreshing = true;
    } else {
      loaded = false;
    }
    loadError = '';

    try {
      const [downloadsResult, healthResult] = await Promise.allSettled([
        systemStore.fetchDownloadSettings(),
        systemStore.fetchSystemHealth(),
        systemStore.refreshIntegrationState(),
        systemStore.fetchMetadataProviders(),
        loadAuthSecurity(),
        loadMountedDiskSpace(),
        systemStore.fetchLogs(),
        systemStore.fetchActivity(),
        fetchLibraryOverview().then((overview) => {
          libraryOverview = overview;
        }),
        systemStore.fetchFolderSourceConfig(),
        accountStore.load(),
        loadTorBoxAccount(),
      ]);

      const downloadsOk = downloadsResult.status === 'fulfilled' && downloadsResult.value;
      const healthOk = healthResult.status === 'fulfilled' && healthResult.value;

      if (!downloadsOk && !healthOk) {
        loadError =
          'Settings could not be loaded. Check that the Flasharr server is reachable and retry.';
        return;
      }

      const downloads = getStoreValue(downloadSettings);
      initialDownloadDir = downloads.directory;
      initialConcurrency = downloads.max_concurrent;
      initialSegments = downloads.segments_per_file;
      initialReassign = downloads.max_reassign_kib;
      initialAutoSpeedUp = downloads.auto_speed_up;
      loaded = true;
    } catch (error) {
      loadError =
        error instanceof Error ? error.message : 'Settings could not be loaded. Retry when ready.';
    } finally {
      refreshing = false;
    }
  }

  onMount(() => {
    systemStore.initIntegrationStatusSync();
    void loadSettings();

    const unsubscribeLogs = systemLogs.subscribe((value) => {
      logs = value;
    });
    const unsubscribeActivity = systemActivity.subscribe((value) => {
      activities = value;
    });

    return () => {
      unsubscribeLogs();
      unsubscribeActivity();
    };
  });

  // Desktop tab strip lives in the shell header, rendered by PageHeader.
  $effect(() => {
    pageHeader.set({
      kind: 'tabs',
      tabs: SETTINGS_TABS,
      active: activeTab,
      onSelect: selectTab,
    });
  });
</script>

<svelte:head>
  <title>Settings - Flasharr</title>
</svelte:head>

<div class="settings-viewport">
  <SettingsMobileTabs active={activeTab} onSelect={selectTab} />

  <div class="settings-sync-strip" aria-label="Settings synchronization status">
    <div class="sync-indicator">
      <Badge variant={$isRealtimeConnected ? 'success' : 'warning'} noDot={false}>
        {$realtimeConnectionIndicator.text}
      </Badge>
      <span class="sync-caption">Live updates via <code>/api/ws</code></span>
    </div>
    <Button
      size="sm"
      variant="ghost"
      icon="refresh"
      loading={refreshing}
      disabled={refreshing || !loaded}
      onclick={() => {
        void loadSettings(true);
      }}
    >
      Refresh
    </Button>
  </div>

  {#if loadError && !loaded}
    <div class="settings-load-error" role="alert">
      <span class="material-icons" aria-hidden="true">error_outline</span>
      <span>{loadError}</span>
      <Button
        variant="secondary"
        size="sm"
        icon="refresh"
        onclick={() => {
          void loadSettings();
        }}
      >
        Retry
      </Button>
    </div>
  {:else if !loaded}
    <div class="settings-skeleton-grid" aria-live="polite" aria-busy="true">
      <div class="skeleton-card skeleton-wide"></div>
      <div class="skeleton-card"></div>
      <div class="skeleton-card"></div>
      <span class="sr-only">Loading Settings…</span>
    </div>
  {:else if activeTab === 'general'}
    <div
      id="settings-tabpanel-general"
      class="settings-panel general-panel"
      role="tabpanel"
      aria-labelledby="settings-tab-general"
    >
      <GeneralTab
        metadataProviders={$metadataProviders}
        storageStatus={resolvedStorageStatus ?? $storageStatus}
        systemHealth={$systemHealth}
        initialAuthConfig={authConfig}
        initialApiKeySet={apiKeySet}
        onRefresh={() => loadSettings(true)}
      />
    </div>
  {:else if activeTab === 'accounts'}
    <div
      id="settings-tabpanel-accounts"
      class="settings-panel account-settings"
      role="tabpanel"
      aria-labelledby="settings-tab-accounts"
    >
      <AccountsTab {torboxConfig} {torboxAccountProfile} onReload={reloadAccounts} />
    </div>
  {:else if activeTab === 'download'}
    <div
      id="settings-tabpanel-download"
      class="settings-panel download-grid"
      role="tabpanel"
      aria-labelledby="settings-tab-download"
    >
      <DownloadTab
        initialDirectory={initialDownloadDir}
        {initialConcurrency}
        {initialSegments}
        {initialReassign}
        {initialAutoSpeedUp}
      />
    </div>
  {:else if activeTab === 'integrations'}
    <div
      id="settings-tabpanel-integrations"
      class="settings-panel integrations-panel"
      role="tabpanel"
      aria-labelledby="settings-tab-integrations"
    >
      <IntegrationsTab
        integrationStatusValue={$integrationStatus}
        {libraryOverview}
        bind:indexerApiKey
      />
    </div>
  {:else if activeTab === 'migration'}
    <div
      id="settings-tabpanel-migration"
      class="settings-panel migration-panel"
      role="tabpanel"
      aria-labelledby="settings-tab-migration"
    >
      <MigrationTab />
    </div>
  {:else if activeTab === 'sources'}
    <div
      id="settings-tabpanel-sources"
      class="settings-panel sources-panel"
      role="tabpanel"
      aria-labelledby="settings-tab-sources"
    >
      <SourcesTab
        integrationStatusValue={$integrationStatus}
        folderImportedSourceCountValue={$importedFolderSources}
        savedFolderSourceUrl={$folderSourceUrl}
      />
    </div>
  {:else}
    <div
      id="settings-tabpanel-logs"
      class="settings-panel logs-panel"
      role="tabpanel"
      aria-labelledby="settings-tab-logs"
    >
      <LogsTab {logs} {activities} bind:activeCategory={logCategory} />
    </div>
  {/if}
</div>

<style>
  .settings-viewport {
    height: 100%;
    min-width: 0;
    overflow: hidden;
    padding: var(--cui-space-md);
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-sm);
    color: var(--cui-text-primary);
  }

  .settings-sync-strip {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--cui-space-sm);
    padding: var(--cui-space-xs) var(--cui-space-md);
    border: 1px solid var(--cui-glass-border);
    background: color-mix(in srgb, var(--cui-surface-2) 78%, transparent);
    flex-shrink: 0;
  }

  .sync-indicator {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--cui-space-xs);
    min-width: 0;
  }

  .sync-caption {
    color: var(--cui-text-tertiary);
    font: 600 0.72rem/1.3 var(--cui-font-mono);
    letter-spacing: 0.04em;
  }

  .sync-caption code {
    padding: 0.1rem 0.35rem;
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-input-bg);
    color: var(--cui-primary);
    font-family: inherit;
  }

  .settings-load-error {
    margin: auto;
    max-width: 640px;
    padding: var(--cui-space-md) var(--cui-space-lg);
    border: 1px solid color-mix(in srgb, var(--cui-danger) 42%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-danger) 10%, var(--cui-surface-1));
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--cui-space-sm);
    color: var(--cui-danger);
    font-size: var(--cui-text-sm);
  }

  .settings-skeleton-grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: var(--cui-space-md);
    max-width: 1220px;
    width: 100%;
    margin: 0 auto;
    flex: 1;
    align-content: start;
  }

  .skeleton-card {
    min-height: 220px;
    border: 1px solid var(--cui-glass-border);
    background: linear-gradient(
      110deg,
      var(--cui-surface-1) 20%,
      color-mix(in srgb, var(--cui-primary) 5%, var(--cui-surface-2)) 50%,
      var(--cui-surface-1) 80%
    );
  }

  .skeleton-wide {
    grid-column: 1 / -1;
    min-height: 190px;
  }

  .settings-panel {
    flex: 1;
    min-height: 0;
    overflow: auto;
    animation: slideUp var(--cui-duration-base) var(--cui-ease-out);
  }

  .general-panel,
  .migration-panel {
    padding-bottom: var(--cui-space-md);
  }

  .account-settings {
    padding: var(--cui-space-xs);
    box-sizing: border-box;
  }

  .download-grid {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: var(--cui-space-md);
    overflow: hidden;
  }

  .integrations-panel {
    display: flex;
    align-items: flex-start;
    overflow: auto;
  }

  .sources-panel {
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }

  .logs-panel {
    overflow: hidden;
    display: flex;
  }

  .logs-panel :global(.log-panel) {
    height: 100%;
    width: 100%;
  }

  .sr-only {
    position: absolute;
    width: 1px;
    height: 1px;
    padding: 0;
    margin: -1px;
    overflow: hidden;
    clip: rect(0, 0, 0, 0);
    white-space: nowrap;
    border: 0;
  }

  @keyframes slideUp {
    from {
      opacity: 0;
      transform: translateY(6px);
    }
    to {
      opacity: 1;
      transform: translateY(0);
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .settings-panel {
      animation: none;
      transition: none;
    }
  }

  @media (max-width: 900px) {
    .settings-viewport {
      overflow: auto;
      height: auto;
      min-height: 100%;
    }
    .settings-panel {
      flex: none;
      overflow: visible;
    }
    .settings-skeleton-grid {
      grid-template-columns: 1fr;
    }
    .integrations-panel :global(.integration-grid) {
      height: auto;
    }
    .sources-panel {
      overflow: visible;
    }
  }

  @media (max-width: 767px) {
    .settings-viewport {
      gap: var(--cui-space-xs);
      padding: var(--cui-space-sm);
    }
    .settings-sync-strip {
      padding: var(--cui-space-xs) var(--cui-space-sm);
    }
    .settings-panel {
      width: 100%;
      min-width: 0;
    }
    .download-grid {
      grid-template-columns: 1fr;
      overflow: visible;
    }
    .integrations-panel,
    .logs-panel {
      overflow: visible;
    }
    .logs-panel :global(.log-panel) {
      height: auto;
      min-height: 360px;
    }
  }
</style>
