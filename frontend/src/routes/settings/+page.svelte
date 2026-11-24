<script lang="ts">
  import { onMount } from 'svelte';
  import { page } from '$app/stores';
  import { Button } from '@media-set/core-ui';
  import {
    systemStore,
    systemLogs,
    systemActivity,
    downloadSettings,
    indexerSettings,
    integrationStatus,
    metadataProviders,
    storageStatus,
    systemHealth,
    folderSourceUrl,
    importedFolderSources,
    type ActivityEvent,
    type LogEntry,
  } from '$lib/stores/system';
  import { accountStore } from '$lib/stores/account.svelte';
  import { fetchLibraryOverview, type LibraryOverview } from '$lib/stores/arr';
  import { get } from 'svelte/store';
  import SettingsMobileTabs from '$lib/components/settings/SettingsMobileTabs.svelte';
  import {
    SETTINGS_TABS,
    nextSettingsTab,
    type SettingsTabId,
  } from '$lib/components/settings/settingsTabs';
  import GeneralTab from '$lib/components/settings/tabs/GeneralTab.svelte';
  import AccountsTab from '$lib/components/settings/tabs/AccountsTab.svelte';
  import DownloadTab from '$lib/components/settings/tabs/DownloadTab.svelte';
  import IntegrationsTab from '$lib/components/settings/tabs/IntegrationsTab.svelte';
  import SourcesTab from '$lib/components/settings/tabs/SourcesTab.svelte';
  import LogsTab from '$lib/components/settings/tabs/LogsTab.svelte';
  import type { TorBoxProfile, TorBoxSettings } from '$lib/stores/system';
  import { torboxSettings, torboxProfile } from '$lib/stores/system';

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

  // ── Global load state ──
  let loaded = $state(false);
  let loadError = $state('');

  // ── Data passed to tabs ──
  let libraryOverview = $state<LibraryOverview | null>(null);
  let indexerApiKey = $state('');
  let torboxConfig = $state<TorBoxSettings | null>(null);
  let torboxAccountProfile = $state<TorBoxProfile | null>(null);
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
    const settings = get(torboxSettings);
    if (settings.enabled && settings.api_key) await systemStore.fetchTorBoxProfile();
    torboxConfig = settings;
    torboxAccountProfile = get(torboxProfile);
  }

  async function reloadAccounts() {
    await Promise.all([accountStore.load(), loadTorBoxAccount()]);
  }

  // ── Loading ──
  async function loadSettings() {
    loaded = false;
    loadError = '';
    try {
      const [downloadsOk, indexerOk, integrationsOk] = await Promise.all([
        systemStore.fetchDownloadSettings(),
        systemStore.fetchIndexerSettings(),
        systemStore.refreshIntegrationState(),
        systemStore.fetchLogs(),
        systemStore.fetchActivity(),
        fetchLibraryOverview().then((overview) => {
          libraryOverview = overview;
        }),
        systemStore.fetchFolderSourceConfig(),
        accountStore.load(),
        loadTorBoxAccount(),
        systemStore.fetchMetadataProviders(),
        systemStore.fetchSystemHealth(),
        systemStore.fetchStorageStatus(),
      ]);
      if (![downloadsOk, indexerOk, integrationsOk].every(Boolean)) {
        loadError = 'Settings could not be loaded.';
        return;
      }
      const downloads = get(downloadSettings);
      initialDownloadDir = downloads.directory;
      initialConcurrency = downloads.max_concurrent;
      initialSegments = downloads.segments_per_file;
      initialReassign = downloads.max_reassign_kib;
      initialAutoSpeedUp = downloads.auto_speed_up;
      indexerApiKey = get(indexerSettings).api_key;
      await Promise.all(
        get(metadataProviders)
          .filter((provider) => provider.configured)
          .map((provider) => systemStore.testMetadataProvider(provider.provider)),
      );
      loaded = true;
    } catch (error) {
      loadError = error instanceof Error ? error.message : 'Settings could not be loaded.';
    }
  }

  let integrationStatusTimer: ReturnType<typeof setInterval> | undefined;

  onMount(() => {
    loadSettings();
    const unsubscribeLogs = systemLogs.subscribe((value) => {
      logs = value;
    });
    const unsubscribeActivity = systemActivity.subscribe((value) => {
      activities = value;
    });

    integrationStatusTimer = setInterval(() => {
      systemStore.fetchIntegrationStatus();
    }, 30000);

    // Desktop tab strip lives in the shell header slot.
    const headerSlot = document.getElementById('header-dynamic-content');
    if (headerSlot) {
      headerSlot.innerHTML = '';
      const tabList = document.createElement('div');
      tabList.className = 'settings-tabs-header media-toggle';
      tabList.setAttribute('role', 'tablist');
      tabList.setAttribute('aria-label', 'Settings sections');
      // Lucian #416 jelly thumb, Flasharr colours: leading edge leads, trailing catches up.
      const thumb = document.createElement('span');
      thumb.className = 'u416-th';
      thumb.setAttribute('aria-hidden', 'true');
      tabList.appendChild(thumb);
      SETTINGS_TABS.forEach((tab) => {
        const button = document.createElement('button');
        button.id = `settings-tab-${tab.id}`;
        button.className = 'toggle-btn';
        button.type = 'button';
        button.setAttribute('role', 'tab');
        button.setAttribute('aria-controls', `settings-tabpanel-${tab.id}`);
        button.setAttribute('tabindex', '-1');
        button.innerHTML = `<span class="material-icons" aria-hidden="true">${tab.icon}</span>${tab.label}`;
        button.onclick = () => {
          selectTab(tab.id);
          queueMicrotask(syncHeaderTabs);
        };
        button.onkeydown = (event) => {
          if (!['ArrowLeft', 'ArrowRight', 'Home', 'End'].includes(event.key)) return;
          event.preventDefault();
          selectTab(nextSettingsTab(tab.id, event.key));
          queueMicrotask(() => {
            syncHeaderTabs();
            document.getElementById(`settings-tab-${activeTab}`)?.focus();
          });
        };
        tabList.appendChild(button);
      });
      headerSlot.appendChild(tabList);
      let lastTabIndex = -1;
      const syncHeaderTabs = () => {
        const buttons = tabList.querySelectorAll('button');
        buttons.forEach((button, index) => {
          const selected = SETTINGS_TABS[index].id === activeTab;
          button.classList.toggle('active', selected);
          button.setAttribute('aria-selected', String(selected));
          button.setAttribute('tabindex', selected ? '0' : '-1');
        });
        const index = SETTINGS_TABS.findIndex((tab) => tab.id === activeTab);
        const selected = buttons[index];
        if (!selected || !thumb) return;
        const first = lastTabIndex < 0;
        const forward = index >= lastTabIndex;
        lastTabIndex = index;
        thumb.style.transitionProperty = 'left, right';
        thumb.style.transitionTimingFunction = 'cubic-bezier(.3,1.25,.45,1)';
        thumb.style.transitionDuration = first
          ? '0s, 0s'
          : forward
            ? '0.62s, 0.38s'
            : '0.38s, 0.62s';
        thumb.style.left = `${selected.offsetLeft}px`;
        thumb.style.right = `${tabList.clientWidth - selected.offsetLeft - selected.offsetWidth}px`;
      };
      syncHeaderTabs();
    }

    return () => {
      if (integrationStatusTimer) clearInterval(integrationStatusTimer);
      unsubscribeLogs();
      unsubscribeActivity();
    };
  });
</script>

<svelte:head>
  <title>Settings - Flasharr</title>
</svelte:head>

<div class="settings-viewport">
  <SettingsMobileTabs active={activeTab} onSelect={selectTab} />
  {#if loadError}
    <div class="settings-load-error" role="alert">
      <span>{loadError}</span><Button
        variant="ghost"
        onclick={() => {
          loadSettings();
        }}>Retry</Button
      >
    </div>
  {:else if !loaded}
    <p class="settings-loading" aria-live="polite">Loading Settings…</p>
  {:else if activeTab === 'general'}
    <div
      id="settings-tabpanel-general"
      class="settings-panel general-settings"
      role="tabpanel"
      aria-labelledby="settings-tab-general"
    >
      <GeneralTab
        metadataProviders={$metadataProviders}
        storageStatus={$storageStatus}
        systemHealth={$systemHealth}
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
  :global(.settings-tabs-header) {
    position: relative;
    display: flex;
    gap: 0.15rem;
    background: #00000059;
    border: 1px solid rgba(255, 255, 255, 0.06);
    border-radius: 10px;
    padding: 0.2rem;
    box-shadow: inset 0 2px 4px #00000080;
  }

  :global(.settings-tabs-header .u416-th) {
    position: absolute;
    top: 0.2rem;
    bottom: 0.2rem;
    border-radius: 8px;
    background: #00f3ff24;
    box-shadow:
      0 0 12px #00f3ff2e,
      inset 0 1px #00f3ff26;
    pointer-events: none;
  }

  :global(.settings-tabs-header .toggle-btn) {
    position: relative;
    z-index: 1;
    min-height: 44px;
    padding: 0.45rem 1rem;
    border-radius: 8px;
    color: #ffffff61;
    background: transparent;
    border: none;
    cursor: pointer;
    transition: color 0.22s cubic-bezier(0.2, 0.8, 0.2, 1);
    font-size: 0.78rem;
    font-family: var(--font-mono, monospace);
  }

  :global(.settings-tabs-header .toggle-btn:focus-visible) {
    outline: 2px solid var(--cui-primary);
    outline-offset: 2px;
  }

  :global(.settings-tabs-header .toggle-btn:hover:not(.active)) {
    color: #ffffffbf;
  }

  :global(.settings-tabs-header .toggle-btn.active) {
    color: #00f3ff;
    text-shadow: 0 0 8px rgba(0, 243, 255, 0.5);
  }

  :global(.settings-tabs-header .toggle-btn .material-icons) {
    font-size: 1.15rem;
    margin-right: 0.35rem;
    vertical-align: middle;
  }

  .settings-viewport {
    height: 100%;
    min-width: 0;
    overflow: hidden;
    padding: 1rem;
    display: flex;
    flex-direction: column;
    gap: 1rem;
    color: var(--cui-text-primary, #f4f7fb);
  }

  .settings-loading,
  .settings-load-error {
    margin: auto;
    color: var(--cui-text-secondary);
    font-size: var(--cui-text-sm);
  }

  .settings-load-error {
    display: flex;
    align-items: center;
    gap: var(--cui-space-sm);
    color: var(--cui-danger);
  }

  .settings-panel {
    flex: 1;
    min-height: 0;
    overflow: auto;
    animation: slideUp 0.22s ease-out;
  }

  .account-settings {
    padding: 0.75rem;
    box-sizing: border-box;
  }

  .download-grid {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 1rem;
    overflow: hidden;
  }

  .integrations-panel {
    display: flex;
    align-items: center;
    overflow: hidden;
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

  @keyframes slideUp {
    from {
      opacity: 0;
      transform: translateY(8px);
    }
    to {
      opacity: 1;
      transform: translateY(0);
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .settings-panel,
    :global(.settings-tabs-header .toggle-btn) {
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
    .integrations-panel :global(.integration-grid) {
      height: auto;
    }
    .sources-panel {
      overflow: visible;
    }
  }

  @media (max-width: 767px) {
    .settings-viewport {
      gap: 0.65rem;
      padding: 0.65rem;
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
