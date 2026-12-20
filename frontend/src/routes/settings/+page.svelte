<script lang="ts">
  import { onMount } from 'svelte';
  import { page } from '$app/stores';
  import { get as getStoreValue } from 'svelte/store';
  import { Button, ErrorState } from '@media-set/core-ui';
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
    type ActivityEvent,
    type LogEntry,
    type StorageStatus,
    type TorBoxProfile,
    type TorBoxSettings,
  } from '$lib/stores/system';
  import { accountStore } from '$lib/stores/account.svelte';
  import { fetchLibraryOverview, type LibraryOverview } from '$lib/stores/arr';
  import { resolve } from '$app/paths';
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

  type SettingsViewId = SettingsTabId | 'migration';

  function resolveViewFromParam(param: string | null): SettingsViewId {
    if (param === 'migration') return 'migration';
    if (SETTINGS_TABS.some((tab) => tab.id === param)) {
      return param as SettingsTabId;
    }
    return 'general';
  }

  // ── Tabs (?tab= query parameter, General is the default) ──
  let logCategory = $state<'services' | 'system'>('services');
  let activeView = $state<SettingsViewId>(resolveViewFromParam($page.url.searchParams.get('tab')));
  let lastSyncedParam = $page.url.searchParams.get('tab');

  $effect(() => {
    const currentParam = $page.url.searchParams.get('tab');
    if (currentParam !== lastSyncedParam) {
      lastSyncedParam = currentParam;
      activeView = resolveViewFromParam(currentParam);
    }
  });

  function selectTab(tab: SettingsTabId) {
    activeView = tab;
    const url = new URL(window.location.href);
    if (tab === 'general') url.searchParams.delete('tab');
    else url.searchParams.set('tab', tab);
    history.replaceState(null, '', url);
  }

  const activeHeaderTab = $derived<SettingsTabId>(
    activeView === 'migration' ? 'general' : activeView,
  );
  const activeMobileTab = $derived<SettingsTabId | null>(
    activeView === 'migration' ? null : activeView,
  );

  // ── Global load & manual refresh state ──
  let loaded = $state(false);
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
    if (!preserveView || !loaded) {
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

  // Desktop tab strip lives in the shell header, rendered by PageHeader (single source of navigation).
  $effect(() => {
    pageHeader.set({
      kind: 'tabs',
      tabs: SETTINGS_TABS,
      active: activeHeaderTab,
      onSelect: selectTab,
    });
  });
</script>

<svelte:head>
  <title>Settings - Flasharr</title>
</svelte:head>

<div class="settings-viewport">
  <SettingsMobileTabs active={activeMobileTab} onSelect={selectTab} />

  <div class="settings-shell">
    <div class="settings-main-column">
      {#if loadError && !loaded}
        <div class="settings-error-wrap">
          <ErrorState
            title="Settings unavailable"
            message={loadError}
            onRetry={() => {
              void loadSettings();
            }}
          />
        </div>
      {:else if !loaded}
        <div class="settings-skeleton-grid" aria-live="polite" aria-busy="true">
          <div class="skeleton-card skeleton-wide"></div>
          <div class="skeleton-card"></div>
          <div class="skeleton-card"></div>
          <span class="sr-only">Loading Settings…</span>
        </div>
      {:else if activeView === 'general'}
        <div
          id="settings-tabpanel-general"
          class="settings-panel general-panel"
          role="tabpanel"
          aria-label="General settings"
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
      {:else if activeView === 'accounts'}
        <div
          id="settings-tabpanel-accounts"
          class="settings-panel account-settings"
          role="tabpanel"
          aria-label="Accounts settings"
        >
          <AccountsTab {torboxConfig} {torboxAccountProfile} onReload={reloadAccounts} />
        </div>
      {:else if activeView === 'download'}
        <div
          id="settings-tabpanel-download"
          class="settings-panel download-grid"
          role="tabpanel"
          aria-label="Download configuration"
        >
          <DownloadTab
            initialDirectory={initialDownloadDir}
            {initialConcurrency}
            {initialSegments}
            {initialReassign}
            {initialAutoSpeedUp}
          />
        </div>
      {:else if activeView === 'sources'}
        <div
          id="settings-tabpanel-sources"
          class="settings-panel sources-panel"
          role="tabpanel"
          aria-label="Sources settings"
        >
          <SourcesTab
            integrationStatusValue={$integrationStatus}
            folderImportedSourceCountValue={$importedFolderSources}
            savedFolderSourceUrl={$folderSourceUrl}
          />
        </div>
      {:else if activeView === 'indexers'}
        <div
          id="settings-tabpanel-indexers"
          class="settings-panel integrations-panel"
          role="tabpanel"
          aria-label="Indexers settings"
        >
          <IntegrationsTab
            mode="indexers"
            integrationStatusValue={$integrationStatus}
            {libraryOverview}
            bind:indexerApiKey
          />
        </div>
      {:else if activeView === 'integrations'}
        <div
          id="settings-tabpanel-integrations"
          class="settings-panel integrations-panel"
          role="tabpanel"
          aria-label="Integrations settings"
        >
          <IntegrationsTab
            mode="integrations"
            {apiKeySet}
            integrationStatusValue={$integrationStatus}
            {libraryOverview}
            bind:indexerApiKey
          />
        </div>
      {:else if activeView === 'migration'}
        <div
          id="settings-tabpanel-migration"
          class="settings-panel migration-panel"
          role="tabpanel"
          aria-label="Migration and disk scan"
        >
          <div class="migration-relocated-banner" role="note">
            <div class="relocated-copy">
              <span class="material-icons" aria-hidden="true">auto_fix_high</span>
              <span>
                <strong>Migration &amp; Disk Scan</strong> now lives in the one-time Setup Wizard (<code
                >
                  /setup?reconfigure=1
                </code>).
              </span>
            </div>
            <Button
              size="sm"
              variant="secondary"
              icon="open_in_new"
              href={resolve('/setup?reconfigure=1&step=4' as '/setup')}
            >
              Launch Setup &amp; Migration Wizard
            </Button>
          </div>
          <MigrationTab />
        </div>
      {:else}
        <div
          id="settings-tabpanel-logs"
          class="settings-panel logs-panel"
          role="tabpanel"
          aria-label="Logs settings"
        >
          <LogsTab {logs} {activities} bind:activeCategory={logCategory} />
        </div>
      {/if}
    </div>
  </div>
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

  .settings-shell {
    display: flex;
    flex-direction: column;
    width: 100%;
    max-width: 1400px;
    margin: 0 auto;
    flex: 1;
    min-height: 0;
    min-width: 0;
  }

  .settings-main-column {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-sm);
    width: 100%;
    min-width: 0;
    min-height: 0;
    flex: 1;
  }

  .settings-error-wrap {
    margin: auto;
    max-width: 640px;
    width: 100%;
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
    border-radius: var(--cui-radius-card, 12px);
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
    overflow-y: auto;
    overflow-x: hidden;
    overscroll-behavior: contain;
    animation: slideUp var(--cui-duration-base) var(--cui-ease-out);
  }

  .general-panel,
  .migration-panel {
    padding-bottom: var(--cui-space-md);
  }

  .migration-relocated-banner {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--cui-space-sm);
    max-width: 1220px;
    margin: 0 auto var(--cui-space-md);
    padding: 0.65rem 0.9rem;
    border: 1px solid color-mix(in srgb, var(--cui-primary) 32%, var(--cui-glass-border));
    border-radius: var(--cui-radius-card, 12px);
    background: color-mix(in srgb, var(--cui-primary) 8%, var(--cui-surface-2));
    font-size: var(--cui-text-sm);
    color: var(--cui-text-secondary);
  }

  .relocated-copy {
    display: flex;
    align-items: center;
    gap: var(--cui-space-xs);
    min-width: 0;
  }

  .relocated-copy .material-icons {
    font-size: 1.15rem;
    color: var(--cui-primary);
    flex-shrink: 0;
  }

  .relocated-copy strong {
    color: var(--cui-text-primary);
  }

  .relocated-copy code {
    padding: 0.1rem 0.35rem;
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-sm, 6px);
    background: var(--cui-input-bg);
    color: var(--cui-primary);
    font-family: var(--cui-font-mono);
    font-size: 0.72rem;
  }

  .account-settings {
    padding: var(--cui-space-xs);
    box-sizing: border-box;
  }

  .download-grid {
    display: block;
    padding-bottom: var(--cui-space-md);
  }

  .integrations-panel {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-md);
    overflow-y: auto;
    overflow-x: hidden;
  }

  .sources-panel {
    display: flex;
    flex-direction: column;
    overflow-y: auto;
    overflow-x: hidden;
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
      overflow: visible;
      height: auto;
      min-height: 100%;
    }
    .settings-shell,
    .settings-main-column {
      flex: none;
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
