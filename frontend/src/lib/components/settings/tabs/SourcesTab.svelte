<script lang="ts">
  import { onMount, onDestroy } from 'svelte';
  import { SvelteDate } from 'svelte/reactivity';
  import { get } from 'svelte/store';
  import { Button } from '@media-set/core-ui';
  import {
    systemStore,
    prowlarrSettings,
    integrationStatusKind,
    integrationStatusLabel,
    type ProwlarrSettings,
  } from '$lib/stores/system';
  import { toasts } from '$lib/stores/toasts';
  import StremioAddonsSettings from '$lib/components/settings/StremioAddonsSettings.svelte';
  import FolderCacheSyncModal, {
    type FolderCacheStatus,
  } from '$lib/components/settings/FolderCacheSyncModal.svelte';
  import FolderCacheRefreshModal from '$lib/components/settings/FolderCacheRefreshModal.svelte';
  import { getFolderCacheStatus, startFolderCacheSync } from '$lib/services/folderSource';

  interface Props {
    integrationStatusValue: import('$lib/stores/system').IntegrationStatusState;
    folderImportedSourceCountValue: number;
    savedFolderSourceUrl: string;
  }
  let { integrationStatusValue, folderImportedSourceCountValue, savedFolderSourceUrl }: Props =
    $props();

  let prowlarrUrl = $state('http://localhost:9696');
  let prowlarrApiKey = $state('');
  let savedProwlarrUrl = $state('');
  let savedProwlarrApiKey = $state('');
  let prowlarrChangedElsewhere = $state(false);
  let testingProwlarr = $state(false);
  let savingProwlarr = $state(false);
  let prowlarrHydrated = $state(false);

  $effect(() => {
    const p = $prowlarrSettings;
    if (!prowlarrHydrated) {
      prowlarrUrl = savedProwlarrUrl = p.url;
      prowlarrApiKey = savedProwlarrApiKey = p.api_key;
      prowlarrHydrated = true;
      return;
    }
    if (p.url !== savedProwlarrUrl || p.api_key !== savedProwlarrApiKey) {
      if (prowlarrUrl !== savedProwlarrUrl || prowlarrApiKey !== savedProwlarrApiKey)
        prowlarrChangedElsewhere = true;
      else {
        prowlarrUrl = savedProwlarrUrl = p.url;
        prowlarrApiKey = savedProwlarrApiKey = p.api_key;
      }
    }
  });

  // Editable form field seeded from the server value and reset when the parent
  // reloads. `bind:value` needs a writable, so this stays `$state` + `$effect`
  // rather than a read-only `$derived`.
  // eslint-disable-next-line svelte/prefer-writable-derived
  let folderSourceInput = $state(savedFolderSourceUrl);
  let folderSourceMessage = $state('');
  let savingFolderSources = $state(false);
  let stagedSourceText = $state('');
  let stagedSourceName = $state('');
  let sourceFileInput = $state<HTMLInputElement | undefined>(undefined);

  let folderCacheStatus = $state<FolderCacheStatus | null>(null);
  let startingCacheSync = $state(false);
  let cacheModalOpen = $state(false);
  let refreshModalOpen = $state(false);
  let cacheStatusTimer: ReturnType<typeof setInterval> | undefined;

  $effect(() => {
    folderSourceInput = savedFolderSourceUrl;
  });

  function resetProwlarrForm(settings: ProwlarrSettings = get(prowlarrSettings)) {
    prowlarrUrl = savedProwlarrUrl = settings.url;
    prowlarrApiKey = savedProwlarrApiKey = settings.api_key;
    prowlarrChangedElsewhere = false;
  }

  async function testProwlarr() {
    testingProwlarr = true;
    const result = await systemStore.testProwlarrConnection({
      enabled: true,
      url: prowlarrUrl,
      api_key: prowlarrApiKey,
      limit: 50,
    });
    const message = result.message || (result.success ? 'Prowlarr connected.' : 'Prowlarr failed.');
    if (result.success) toasts.success(message);
    else toasts.error(message);
    testingProwlarr = false;
  }
  async function saveProwlarr() {
    savingProwlarr = true;
    const result = await systemStore.saveProwlarrSettings({
      enabled: true,
      url: prowlarrUrl,
      api_key: prowlarrApiKey,
      limit: 50,
    });
    savingProwlarr = false;
    if (result.success) resetProwlarrForm();
    const message =
      result.message || (result.success ? 'Prowlarr settings saved.' : 'Failed to save Prowlarr.');
    if (result.success) toasts.success(message);
    else toasts.error(message);
  }

  async function stageSourceFile(files: FileList | null | undefined) {
    const file = files?.[0];
    if (!file) return;
    if (!file.name.toLowerCase().endsWith('.txt')) {
      folderSourceMessage = 'Choose a .txt source list.';
      return;
    }
    if (file.size === 0 || file.size > 1024 * 1024) {
      folderSourceMessage = 'Source list must be between 1 byte and 1 MiB.';
      return;
    }
    stagedSourceText = await file.text();
    stagedSourceName = file.name;
    folderSourceMessage = '';
  }

  async function updateFolderSources() {
    savingFolderSources = true;
    folderSourceMessage = '';
    const text = stagedSourceText.trim();
    const url = folderSourceInput.trim();
    const result = text
      ? await systemStore.importFolderSources(text)
      : url !== savedFolderSourceUrl
        ? await systemStore.saveFolderSourceConfig(url)
        : { success: false, message: 'Enter a remote text-file URL or upload a local .txt list.' };
    savingFolderSources = false;
    folderSourceMessage =
      result.message ||
      (result.success ? 'Folder sources updated' : 'Folder sources could not be updated');
    if (result.success) {
      if (text) {
        stagedSourceText = '';
        stagedSourceName = '';
      }
      await fetchFolderCacheStatus();
    }
  }

  async function fetchFolderCacheStatus() {
    folderCacheStatus = await getFolderCacheStatus();
  }

  function cacheIsStale(): boolean {
    const lastSync = Number(folderCacheStatus?.last_sync);
    return !Number.isFinite(lastSync) || Date.now() / 1000 - lastSync > 86400;
  }
  function cacheHealth(): 'syncing' | 'attention' | 'ready' | 'empty' {
    if (folderCacheStatus?.is_syncing) return 'syncing';
    if (
      folderCacheStatus?.last_error ||
      folderCacheStatus?.progress.outcome === 'failed' ||
      ((folderCacheStatus?.total_items ?? 0) > 0 && cacheIsStale())
    )
      return 'attention';
    return folderCacheStatus?.total_items ? 'ready' : 'empty';
  }
  function nextScheduledSync(): string {
    const now = new SvelteDate();
    const next = new SvelteDate(now);
    next.setHours(1, 0, 0, 0);
    if (next <= now) next.setDate(next.getDate() + 1);
    return next.toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' });
  }
  function cacheSummary(): string {
    const folders = folderCacheStatus?.folder_count ?? 0;
    const health = cacheHealth();
    const label =
      health === 'syncing'
        ? 'Syncing'
        : health === 'ready'
          ? 'Healthy'
          : health === 'attention'
            ? 'Needs attention'
            : 'Not indexed';
    return `${folders} folders cached · ${label} · Next sync ${nextScheduledSync()}`;
  }

  async function startCacheSync() {
    cacheModalOpen = true;
    if (startingCacheSync || folderCacheStatus?.is_syncing) {
      await fetchFolderCacheStatus();
      return;
    }
    startingCacheSync = true;
    const result = await startFolderCacheSync();
    startingCacheSync = false;
    await fetchFolderCacheStatus();
    if (result.ok) toasts.success(result.message);
    else if (result.alreadyRunning) toasts.success(result.message);
    else toasts.error(result.message);
  }

  async function refreshSingleFolder(folderUrl: string): Promise<string | null> {
    void folderUrl;
    toasts.error('Folder refresh is not available in this build.');
    return 'Folder refresh is not available in this build.';
  }

  onMount(() => {
    fetchFolderCacheStatus();
    cacheStatusTimer = setInterval(() => {
      if (folderCacheStatus?.is_syncing) fetchFolderCacheStatus();
    }, 2000);
  });

  onDestroy(() => {
    if (cacheStatusTimer) clearInterval(cacheStatusTimer);
  });
</script>

<div class="sources-layout">
  <aside class="sources-rail" aria-label="Source connections">
    <article class="bento-card bento-prowlarr" aria-labelledby="source-prowlarr-title">
      <div class="bento-head orange-accent">
        <img class="head-logo" src="/images/integrations/prowlarr.svg" alt="" />
        <h2 id="source-prowlarr-title">PROWLARR</h2>
      </div>
      <div class="card-banner orange-banner">
        <div class="banner-dots"></div>
        <div class="banner-logo-ring glow">
          <img src="/images/integrations/prowlarr.svg" alt="Prowlarr" /><span
            class="banner-status-dot"
            class:active={integrationStatusKind(
              integrationStatusValue.prowlarr,
              testingProwlarr || savingProwlarr,
            ) === 'connected'}
            class:unreachable={integrationStatusKind(
              integrationStatusValue.prowlarr,
              testingProwlarr || savingProwlarr,
            ) === 'unreachable'}
            role="status"
            aria-label={`Prowlarr: ${integrationStatusLabel(integrationStatusValue.prowlarr, testingProwlarr || savingProwlarr)}`}
          ></span>
        </div>
      </div>
      <div class="bento-body">
        {#if prowlarrChangedElsewhere}
          <button class="reload-config" onclick={() => resetProwlarrForm()}
            >Configuration changed elsewhere · Reload</button
          >
        {/if}
        <div class="inline-field">
          <label class="inline-label" for="prowlarr-url">URL</label><input
            id="prowlarr-url"
            class="inline-input-edit"
            bind:value={prowlarrUrl}
            placeholder="http://localhost:9696"
          />
        </div>
        <div class="inline-field">
          <label class="inline-label" for="prowlarr-key">KEY</label><input
            id="prowlarr-key"
            class="inline-input-edit mono"
            type="password"
            bind:value={prowlarrApiKey}
            placeholder="API Key"
          />
        </div>
        <div class="compact-actions">
          <div>
            <Button
              variant="ghost"
              size="sm"
              width="100%"
              loading={testingProwlarr}
              disabled={testingProwlarr || savingProwlarr}
              onclick={testProwlarr}><span class="material-icons">sync_alt</span> VERIFY</Button
            >
          </div>
          <div>
            <Button
              accent="#f97316"
              size="sm"
              width="100%"
              loading={savingProwlarr}
              disabled={savingProwlarr ||
                (prowlarrUrl === savedProwlarrUrl && prowlarrApiKey === savedProwlarrApiKey)}
              onclick={saveProwlarr}>SAVE</Button
            >
          </div>
        </div>
      </div>
    </article>
    <article class="bento-card bento-fshare" aria-labelledby="source-fshare-title">
      <div class="bento-head fshare-accent">
        <img class="head-logo" src="/images/logo_fshare.png" alt="" />
        <h2 id="source-fshare-title">FSHARE CACHE</h2>
      </div>
      <div class="card-banner fshare-banner">
        <div class="banner-dots"></div>
        <div class="banner-logo-ring glow">
          <img src="/images/logo_fshare.png" alt="Fshare" />
        </div>
      </div>
      <div class="bento-body fshare-body">
        <p class="cache-summary" class:stale={cacheHealth() === 'attention'} role="status">
          {cacheSummary()}
        </p>
        <div class="source-entry">
          <input
            id="fshare-source-url"
            aria-label="Remote Fshare source text-file URL"
            bind:value={folderSourceInput}
            placeholder="https://gist.githubusercontent.com/.../fshare_folder_list.txt"
          />
          <Button
            class="upload-button"
            variant="ghost"
            size="sm"
            title="Upload local .txt list"
            onclick={() => sourceFileInput?.click()}
            ><span class="material-icons" aria-hidden="true">upload_file</span><span class="sr-only"
              >Upload local .txt list</span
            ></Button
          >
          <input
            bind:this={sourceFileInput}
            class="source-file-input"
            type="file"
            accept=".txt,text/plain"
            onchange={(event) => stageSourceFile(event.currentTarget.files)}
          />
        </div>
        <small class="source-helper"
          >{stagedSourceName
            ? `${stagedSourceName} staged · remote URL retained`
            : folderImportedSourceCountValue
              ? `${folderImportedSourceCountValue} local source${folderImportedSourceCountValue === 1 ? '' : 's'} stored · remote URL optional`
              : 'Remote text-file URL · local .txt optional'}</small
        >
        {#if folderSourceMessage}
          <p
            class="settings-result"
            class:success={folderSourceMessage.includes('Imported')}
            class:error={!folderSourceMessage.includes('Imported')}
            role={folderSourceMessage.includes('Imported') ? 'status' : 'alert'}
          >
            {folderSourceMessage}
          </p>
        {/if}
        <div class="fshare-actions">
          <Button
            size="sm"
            accent="#ef5350"
            width="100%"
            loading={savingFolderSources}
            disabled={savingFolderSources ||
              (!stagedSourceText.trim() && folderSourceInput.trim() === savedFolderSourceUrl)}
            onclick={updateFolderSources}>UPDATE</Button
          >
          <Button
            size="sm"
            variant="ghost"
            width="100%"
            loading={startingCacheSync}
            onclick={startCacheSync}>SYNC</Button
          >
        </div>
        <Button
          class="singular-sync"
          accent="#ef5350"
          icon="autorenew"
          size="sm"
          width="100%"
          onclick={() => (refreshModalOpen = true)}>SINGULAR SYNC</Button
        >
      </div>
    </article>
  </aside>
  <main class="sources-main"><StremioAddonsSettings /></main>
</div>

<FolderCacheSyncModal
  open={cacheModalOpen}
  status={folderCacheStatus}
  onclose={() => (cacheModalOpen = false)}
/>
<FolderCacheRefreshModal
  open={refreshModalOpen}
  onclose={() => (refreshModalOpen = false)}
  onsubmit={refreshSingleFolder}
/>

<style>
  .sources-layout {
    display: grid;
    grid-template-columns: minmax(0, 35fr) minmax(0, 65fr);
    grid-template-rows: auto;
    align-items: stretch;
    gap: 1rem;
    min-height: 0;
    overflow: hidden;
  }
  .sources-rail {
    display: flex;
    min-width: 0;
    min-height: 0;
    flex-direction: column;
    gap: 1rem;
  }
  .sources-main {
    min-width: 0;
    min-height: 0;
    overflow: hidden;
    contain: size;
  }
  .bento-prowlarr {
    --card-accent: rgba(249, 115, 22, 0.5);
  }
  .sources-rail .bento-head {
    position: relative;
    overflow: hidden;
    border-left: 3px solid var(--card-accent);
    font-family: var(--cui-font-mono, monospace);
  }
  .sources-rail .bento-head:after,
  .banner-dots {
    content: '';
    position: absolute;
    inset: 0;
    background-image: radial-gradient(rgba(0, 0, 0, 0.25) 1px, transparent 1px);
    background-size: 6px 6px;
  }
  .sources-rail .bento-head:after {
    mask-image: linear-gradient(to right, #000, transparent 70%);
  }
  .sources-rail .bento-head > * {
    position: relative;
    z-index: 1;
  }
  .bento-head h2 {
    flex: 1;
    margin: 0;
    color: #fff;
    font-size: 0.7rem;
    font-weight: 900;
    letter-spacing: 0.1em;
  }
  .bento-head .head-logo {
    width: 22px;
    height: 22px;
    object-fit: contain;
    filter: drop-shadow(0 0 6px rgba(249, 115, 22, 0.55));
  }
  .card-banner {
    position: relative;
    display: flex;
    align-items: center;
    justify-content: center;
    height: 72px;
    flex-shrink: 0;
  }
  .orange-banner {
    background: linear-gradient(135deg, #f9731626, #c2410c0f 50%, #0a0a0f80);
  }
  .banner-logo-ring {
    position: relative;
    z-index: 1;
    display: grid;
    place-items: center;
    width: 48px;
    height: 48px;
  }
  .banner-logo-ring > img {
    width: 44px;
    height: 44px;
    object-fit: contain;
    filter: drop-shadow(0 0 10px rgba(249, 115, 22, 0.7))
      drop-shadow(0 0 20px rgba(249, 115, 22, 0.35));
  }
  .banner-status-dot {
    position: absolute;
    right: -3px;
    bottom: -3px;
    width: 11px;
    height: 11px;
    border: 2px solid rgba(8, 10, 15, 0.95);
    border-radius: 50%;
    background: #50505ad9;
  }
  .banner-status-dot.active {
    background: #22c55e;
    box-shadow: 0 0 8px #22c55ed9;
  }
  .banner-status-dot.unreachable {
    background: #ef4444;
    box-shadow: 0 0 8px #ef4444bf;
  }
  .reload-config {
    width: fit-content;
    padding: 0.3rem 0;
    border: 0;
    background: none;
    color: #fbbf24;
    font-size: var(--cui-text-xs);
    text-align: left;
    cursor: pointer;
  }
  .reload-config:focus-visible {
    outline: 2px solid var(--cui-primary);
    outline-offset: 2px;
  }
  .bento-body {
    display: flex;
    flex: 1;
    min-height: 0;
    flex-direction: column;
    padding: 0.6rem 0.85rem;
  }
  .bento-body .inline-field {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto;
    align-items: center;
    gap: 0.4rem;
    padding: 0.55rem 0;
    border-bottom: 1px solid rgba(255, 255, 255, 0.03);
  }
  .bento-body .inline-label {
    grid-column: 1/-1;
    color: #ffffff59;
    font: 700 0.72rem/1 var(--cui-font-mono, monospace);
    letter-spacing: 0.1em;
  }
  .bento-body .inline-input-edit {
    grid-column: 1;
    min-width: 0;
    padding: 0.05rem 0.2rem;
    border: 0;
    border-bottom: 1px solid rgba(255, 255, 255, 0.06);
    outline: none;
    background: transparent;
    color: #fffc;
    font-size: 0.8rem;
  }
  .bento-body .inline-input-edit:focus-visible {
    outline: 2px solid #f97316;
    outline-offset: 2px;
  }
  .mono {
    font-family: var(--cui-font-mono, monospace);
    font-size: 0.72rem;
  }
  .compact-actions {
    display: flex;
    gap: 0.4rem;
    margin-top: auto;
    padding-top: 0.6rem;
  }
  .compact-actions > div {
    display: flex;
  }
  .compact-actions > div:first-child {
    flex: 4;
  }
  .compact-actions > div:last-child {
    flex: 6;
  }
  .compact-actions :global(.flasharr-btn) {
    height: 44px;
    min-height: 44px;
    box-sizing: border-box;
  }
  .bento-fshare {
    --card-accent: rgba(239, 83, 80, 0.5);
  }
  .fshare-accent {
    border-left-color: #ef535080;
  }
  .fshare-banner {
    background: linear-gradient(135deg, #ef535026, #b423280f 50%, #0a0a0f80);
  }
  .fshare-banner .banner-logo-ring > img {
    filter: drop-shadow(0 0 10px rgba(239, 83, 80, 0.7))
      drop-shadow(0 0 20px rgba(239, 83, 80, 0.35));
  }
  .fshare-body {
    gap: 0.55rem;
  }
  .cache-summary {
    margin: 0;
    padding: 0.55rem 0;
    border-top: 1px solid rgba(239, 83, 80, 0.2);
    border-bottom: 1px solid rgba(239, 83, 80, 0.2);
    color: var(--cui-text-secondary);
    font-size: 0.7rem;
    line-height: 1.5;
  }
  .cache-summary.stale,
  .settings-result.error {
    color: var(--cui-danger);
  }
  .source-entry {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto;
    gap: 0.45rem;
    align-items: stretch;
  }
  .source-entry > input {
    min-width: 0;
    height: 32px;
    box-sizing: border-box;
    padding: 0 0.65rem;
    border: 1px solid rgba(239, 83, 80, 0.25);
    border-radius: 8px;
    background: var(--cui-surface-0);
    color: var(--cui-text-primary);
    font: var(--cui-text-xs) var(--cui-font-body);
  }
  .source-entry > input:focus-visible {
    outline: 2px solid #ef5350;
    outline-offset: 2px;
  }
  :global(.upload-button.flasharr-btn) {
    display: grid;
    place-items: center;
    width: 36px;
    min-width: 36px;
    height: 32px;
    min-height: 32px;
    padding: 0;
    border-color: #ef535059;
    color: #ff8a87;
  }
  :global(.upload-button.flasharr-btn .material-icons) {
    font-size: 1rem;
  }
  .source-file-input {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
  }
  .source-helper {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--cui-text-tertiary);
    font-size: 0.65rem;
  }
  .fshare-actions {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 0.45rem;
    margin-top: auto;
  }
  .fshare-actions :global(.flasharr-btn),
  :global(.singular-sync.flasharr-btn) {
    height: 44px;
    min-height: 44px;
  }
  :global(.singular-sync.flasharr-btn) {
    position: relative;
    overflow: hidden;
  }
  :global(.singular-sync.flasharr-btn:before) {
    content: '';
    position: absolute;
    inset: 0;
    background-image: radial-gradient(rgba(80, 0, 0, 0.45) 1px, transparent 1px);
    background-size: 6px 6px;
    pointer-events: none;
    mask-image: linear-gradient(to right, #000, transparent 70%);
  }
  :global(.singular-sync.flasharr-btn > *) {
    position: relative;
    z-index: 1;
  }
  .settings-result {
    margin: 0;
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
  }
  .settings-result.success {
    color: var(--cui-success);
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
  @media (max-width: 900px) {
    .sources-layout {
      height: auto;
      overflow: visible;
      grid-template-columns: 1fr;
    }
    .sources-rail {
      display: grid;
      overflow: visible;
      grid-template-columns: repeat(2, minmax(0, 1fr));
    }
    .sources-main {
      position: static;
      min-height: 0;
      overflow: visible;
      contain: none;
    }
  }
  @media (max-width: 560px) {
    .sources-rail {
      grid-template-columns: 1fr;
    }
    .source-entry {
      grid-template-columns: minmax(0, 1fr) auto;
    }
    .fshare-actions {
      grid-template-columns: 1fr;
    }
  }
</style>
