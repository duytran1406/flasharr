<script lang="ts">
  import { ArrowLeft } from 'lucide-svelte';
  import { onMount, tick } from 'svelte';
  import { page } from '$app/stores';
  import { get as getStoreValue } from 'svelte/store';
  import { Button, ErrorState } from '@media-set/core-ui';
  import { get as apiGet } from '$lib/api/client';
  import type { ApiKeyStatusResponse } from '$lib/api/generated/ApiKeyStatusResponse';
  import type { AuthConfigResponse } from '$lib/api/generated/AuthConfigResponse';
  import type { DiskSpaceListDto } from '$lib/api/generated/DiskSpaceListDto';
  import { summarizeDiskSpace } from '$lib/utils/diskSpace';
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
  import { authStore } from '$lib/stores/auth.svelte';
  import { fetchLibraryOverview, type LibraryOverview } from '$lib/stores/arr';
  import { resolve } from '$app/paths';
  import SettingsMobileTabs from '$lib/components/settings/SettingsMobileTabs.svelte';
  import type { SettingsSearchTarget } from '$lib/components/settings/settingsSearchIndex';
  import { SETTINGS_TABS, type SettingsTabId } from '$lib/components/settings/settingsTabs';
  import { pageHeader } from '$lib/stores/pageHeader.svelte';
  import GeneralTab from '$lib/components/settings/tabs/GeneralTab.svelte';
  import DownloadTab from '$lib/components/settings/tabs/DownloadTab.svelte';
  import IntegrationsTab from '$lib/components/settings/tabs/IntegrationsTab.svelte';
  import MigrationTab from '$lib/components/settings/tabs/MigrationTab.svelte';
  import SourcesTab from '$lib/components/settings/tabs/SourcesTab.svelte';
  import LogsTab from '$lib/components/settings/tabs/LogsTab.svelte';

  type SettingsViewId = SettingsTabId | 'migration';

  function resolveViewFromParam(param: string | null): SettingsViewId {
    if (param === 'migration') return 'migration';
    if (param === 'indexers') return 'sources';
    if (param === 'accounts') return 'general';
    if (SETTINGS_TABS.some((tab) => tab.id === param)) {
      return param as SettingsTabId;
    }
    return 'general';
  }

  // ── Tabs (?tab= query parameter, General is the default) ──
  let logCategory = $state<'services' | 'system'>('services');
  let requestedGeneralPanelId = $state<string | null>(
    $page.url.searchParams.get('tab') === 'accounts' ? 'accounts' : null,
  );
  let requestedSourcePanelId = $state<string | null>(null);
  let requestedIntegrationPanelId = $state<string | null>(null);
  let highlightTimer: ReturnType<typeof setTimeout> | null = null;
  let activeView = $state<SettingsViewId>(resolveViewFromParam($page.url.searchParams.get('tab')));
  let lastSyncedParam = $page.url.searchParams.get('tab');

  $effect(() => {
    const currentParam = $page.url.searchParams.get('tab');
    if (currentParam !== lastSyncedParam) {
      lastSyncedParam = currentParam;
      activeView = resolveViewFromParam(currentParam);
      if (currentParam === 'accounts') {
        requestedGeneralPanelId = 'accounts';
      }
    }
  });

  function selectTab(tab: SettingsTabId) {
    activeView = tab;
    const url = new URL(window.location.href);
    if (tab === 'general') url.searchParams.delete('tab');
    else url.searchParams.set('tab', tab);
    history.replaceState(null, '', url);
  }

  async function navigateToSetting(target: SettingsSearchTarget) {
    activeView = target.tab;
    const url = new URL(window.location.href);
    if (target.tab === 'general') url.searchParams.delete('tab');
    else url.searchParams.set('tab', target.tab);
    history.replaceState(null, '', url);

    if (target.tab === 'general' && target.panelId) {
      requestedGeneralPanelId = target.panelId;
    }
    if (target.tab === 'sources' && target.panelId) {
      requestedSourcePanelId = target.panelId;
    }
    if (target.tab === 'integrations' && target.panelId) {
      requestedIntegrationPanelId = target.panelId;
    }

    await tick();
    requestAnimationFrame(() => {
      const anchorId = target.anchorId;
      if (!anchorId) return;
      const el = document.getElementById(anchorId);
      if (!el) return;
      const focusTarget = (el.closest('article, section, .bento-card') as HTMLElement | null) ?? el;
      const reduced = window.matchMedia('(prefers-reduced-motion: reduce)').matches;
      focusTarget.scrollIntoView({ behavior: reduced ? 'auto' : 'smooth', block: 'center' });
      focusTarget.classList.remove('settings-search-hit');
      void focusTarget.offsetWidth;
      focusTarget.classList.add('settings-search-hit');
      if (highlightTimer) clearTimeout(highlightTimer);
      highlightTimer = setTimeout(() => {
        focusTarget.classList.remove('settings-search-hit');
        highlightTimer = null;
      }, 1400);
    });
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
      const summary = summarizeDiskSpace(diskList);
      if (summary.rootCount === 0) {
        await systemStore.fetchStorageStatus();
        resolvedStorageStatus = getStoreValue(storageStatus);
        return;
      }
      resolvedStorageStatus = {
        path: summary.paths.join(' · '),
        mounted: true,
        read_only: false,
        total_bytes: summary.totalBytes,
        available_bytes: summary.freeBytes,
        used_bytes: summary.usedBytes,
        used_percent: summary.usedPercent,
        message:
          summary.rootCount === 1
            ? 'Embedded library root mounted'
            : summary.uniqueVolumes === 1
              ? `${summary.rootCount} library roots sharing 1 volume`
              : `${summary.rootCount} library roots across ${summary.uniqueVolumes} volumes`,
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
    if (authStore.isViewer) return;
    systemStore.initIntegrationStatusSync();
    void loadSettings();

    const unsubscribeLogs = systemLogs.subscribe((value) => {
      logs = value;
    });
    const unsubscribeActivity = systemActivity.subscribe((value) => {
      activities = value;
    });

    return () => {
      if (highlightTimer) clearTimeout(highlightTimer);
      unsubscribeLogs();
      unsubscribeActivity();
    };
  });

  // Visible tablist lives inside .settings-viewport; pageHeader drives the Breadcrumb and in-page tab jumps.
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
  {#if authStore.isViewer}
    <div class="settings-error-wrap">
      <ErrorState
        title="View-only access"
        message="Settings are restricted to administrators."
      />
    </div>
  {:else}
    <SettingsMobileTabs
      active={activeMobileTab}
      onSelect={selectTab}
      onNavigate={navigateToSetting}
    />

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
    <GeneralTab
      metadataProviders={$metadataProviders}
      storageStatus={resolvedStorageStatus ?? $storageStatus}
      systemHealth={$systemHealth}
      {libraryOverview}
      initialAuthConfig={authConfig}
      initialApiKeySet={apiKeySet}
      requestedPanelId={requestedGeneralPanelId}
      {torboxConfig}
      {torboxAccountProfile}
      onReloadAccounts={reloadAccounts}
      onRefresh={() => loadSettings(true)}
    />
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
        requestedPanelId={requestedSourcePanelId}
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
        {apiKeySet}
        integrationStatusValue={$integrationStatus}
        {libraryOverview}
        requestedPanelId={requestedIntegrationPanelId}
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
      <Button size="sm" variant="ghost" href={resolve('/settings')}
        ><ArrowLeft size={16} aria-hidden="true" /> Back to Settings</Button
      >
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
  {/if}
</div>

<style>
  .settings-viewport {
    height: 100%;
    min-width: 0;
    overflow: hidden;
    padding: var(--cui-screen-margin);
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-sm);
    color: var(--cui-text-primary);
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
    width: 100%;
    flex: 1;
    align-content: start;
  }

  .skeleton-card {
    min-height: 220px;
    border: 1px solid var(--cui-line);
    border-radius: var(--cui-radius-surface);
    background: var(--cui-surface-1);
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
    scrollbar-gutter: stable;
  }

  .migration-panel {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: var(--cui-space-sm);
    padding-bottom: var(--cui-space-md);
  }

  :global(.settings-search-hit) {
    outline: 2px solid var(--cui-primary);
    outline-offset: 2px;
    box-shadow: 0 0 24px color-mix(in srgb, var(--cui-primary) 28%, transparent);
    transition:
      outline-color var(--cui-duration-base) var(--cui-ease-out),
      box-shadow var(--cui-duration-base) var(--cui-ease-out);
  }

  .download-grid {
    display: block;
    padding-bottom: var(--cui-space-sm);
  }

  .integrations-panel {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    overflow: hidden;
    overscroll-behavior: contain;
  }

  .sources-panel {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    overflow: hidden;
    overscroll-behavior: contain;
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
    clip-path: inset(50%);
    white-space: nowrap;
    border: 0;
  }

  @media (max-width: 900px) {
    .settings-viewport {
      overflow: visible;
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
    .integrations-panel,
    .sources-panel {
      flex: none;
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
