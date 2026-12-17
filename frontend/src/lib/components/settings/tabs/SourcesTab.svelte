<script lang="ts">
  import { onMount } from 'svelte';
  import { SvelteDate } from 'svelte/reactivity';
  import { get as getStore } from 'svelte/store';
  import { Button } from '@media-set/core-ui';
  import { api } from '$lib/api/client';
  import { ApiError } from '$lib/api/errors';
  import type { AddFolderSourceRequest } from '$lib/api/generated/AddFolderSourceRequest';
  import type { FolderSourceDto } from '$lib/api/generated/FolderSourceDto';
  import type { FolderSourceListDto } from '$lib/api/generated/FolderSourceListDto';
  import type { SyncStatusDto } from '$lib/api/generated/SyncStatusDto';
  import {
    systemStore,
    prowlarrSettings,
    importedFolderSources,
    integrationStatusKind,
    integrationStatusLabel,
    type IntegrationStatusState,
    type ProwlarrSettings,
  } from '$lib/stores/system';
  import { toasts } from '$lib/stores/toasts';
  import StremioAddonsSettings from '$lib/components/settings/StremioAddonsSettings.svelte';

  interface ImportFolderSourcesPayload {
    content?: string;
    use_bundled_default?: boolean;
  }

  interface ImportFolderSourcesResult {
    added: number;
    skipped: number;
    invalid: number;
    total: number;
  }

  interface Props {
    integrationStatusValue: IntegrationStatusState;
    folderImportedSourceCountValue?: number;
    savedFolderSourceUrl?: string;
  }

  let {
    integrationStatusValue,
    folderImportedSourceCountValue = 0,
    savedFolderSourceUrl = '',
  }: Props = $props();

  const INITIAL_VISIBLE_SOURCES = 50;
  const VISIBLE_STEP = 100;
  const MAX_TXT_FILE_BYTES = 2 * 1024 * 1024;

  // ── Prowlarr connection state ──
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
      if (prowlarrUrl !== savedProwlarrUrl || prowlarrApiKey !== savedProwlarrApiKey) {
        prowlarrChangedElsewhere = true;
      } else {
        prowlarrUrl = savedProwlarrUrl = p.url;
        prowlarrApiKey = savedProwlarrApiKey = p.api_key;
      }
    }
  });

  function resetProwlarrForm(settings: ProwlarrSettings = getStore(prowlarrSettings)) {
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

  // ── Fshare Catalog Sources & Sync state ──
  let sources = $state<FolderSourceDto[]>([]);
  let syncStatus = $state<SyncStatusDto | null>(null);
  let loadingCatalog = $state(false);
  let catalogHydrated = $state(false);

  let singleUrl = $state('');
  let singleLabel = $state('');
  let addingSingle = $state(false);

  let bulkContent = $state('');
  let stagedFileName = $state('');
  let sourceFileInput = $state<HTMLInputElement | undefined>(undefined);
  let importingBulk = $state(false);
  let loadingBundled = $state(false);

  let startingSync = $state(false);
  let deletingSourceId = $state<string | null>(null);

  let filterQuery = $state('');
  let visibleCount = $state(INITIAL_VISIBLE_SOURCES);

  let catalogNotice = $state('');
  let catalogNoticeKind = $state<'ok' | 'error' | ''>('');

  let filteredSources = $derived.by(() => {
    const q = filterQuery.trim().toLowerCase();
    if (!q) return sources;
    return sources.filter(
      (item) =>
        item.label.toLowerCase().includes(q) ||
        item.code.toLowerCase().includes(q) ||
        item.url.toLowerCase().includes(q),
    );
  });

  let visibleSources = $derived(filteredSources.slice(0, visibleCount));
  let displayedFolderCount = $derived(
    catalogHydrated ? sources.length : folderImportedSourceCountValue,
  );
  let singleUrlPlaceholder = $derived(
    savedFolderSourceUrl.trim() || 'https://www.fshare.vn/folder/...',
  );

  let indexedItemCount = $derived(Number(syncStatus?.total_items ?? 0));
  let syncStateLabel = $derived.by(() => {
    const raw = syncStatus?.status ?? 'idle';
    if (raw === 'syncing') return 'SYNCING';
    if (raw === 'failed') return 'FAILED';
    return 'IDLE';
  });

  let formattedLastSync = $derived.by(() => {
    const raw = syncStatus?.last_sync;
    if (raw === null || raw === undefined) return 'Never synced';
    const secs = Number(raw);
    if (!Number.isFinite(secs) || secs <= 0) return 'Never synced';
    return new SvelteDate(secs * 1000).toLocaleString([], {
      month: 'short',
      day: '2-digit',
      hour: '2-digit',
      minute: '2-digit',
    });
  });

  function setCatalogFeedback(message: string, isError = false, showToast = false) {
    catalogNotice = message;
    catalogNoticeKind = isError ? 'error' : 'ok';
    if (showToast) {
      if (isError) toasts.error(message);
      else toasts.success(message);
    }
  }

  function errorMessageOf(err: unknown, fallback: string): string {
    if (err instanceof ApiError) return err.message || fallback;
    if (err instanceof Error) return err.message || fallback;
    return fallback;
  }

  async function loadCatalogState() {
    loadingCatalog = true;
    try {
      const [sourceList, status] = await Promise.all([
        api.get<FolderSourceListDto>('/api/catalog/sources'),
        api.get<SyncStatusDto>('/api/catalog/sync-status'),
      ]);
      sources = sourceList.sources;
      syncStatus = status;
      catalogHydrated = true;
      importedFolderSources.set(sourceList.sources.length);
    } catch (err) {
      setCatalogFeedback(errorMessageOf(err, 'Unable to load Fshare catalog sources.'), true);
    } finally {
      loadingCatalog = false;
    }
  }

  async function addSingleSource() {
    const url = singleUrl.trim();
    if (!url) {
      setCatalogFeedback('Enter an Fshare folder URL to add.', true);
      return;
    }
    addingSingle = true;
    catalogNotice = '';
    try {
      const label = singleLabel.trim();
      const payload: AddFolderSourceRequest = {
        url,
        label: label ? label : null,
      };
      const created = await api.post<FolderSourceDto>('/api/catalog/sources', payload);
      singleUrl = '';
      singleLabel = '';
      await loadCatalogState();
      setCatalogFeedback(`Added Fshare source ${created.label} (${created.code}).`, false, true);
    } catch (err) {
      setCatalogFeedback(
        errorMessageOf(err, 'Could not add Fshare folder source. Verify the URL format.'),
        true,
        true,
      );
    } finally {
      addingSingle = false;
    }
  }

  async function stageSourceFile(files: FileList | null | undefined) {
    const file = files?.[0];
    if (!file) return;
    if (!file.name.toLowerCase().endsWith('.txt')) {
      setCatalogFeedback('Choose a .txt folder list file.', true);
      return;
    }
    if (file.size === 0 || file.size > MAX_TXT_FILE_BYTES) {
      setCatalogFeedback('Folder list file must be between 1 byte and 2 MiB.', true);
      return;
    }
    bulkContent = await file.text();
    stagedFileName = file.name;
    setCatalogFeedback(`Staged ${file.name}. Click Import Bulk URLs to apply.`, false);
    if (sourceFileInput) sourceFileInput.value = '';
  }

  function clearBulkInput() {
    bulkContent = '';
    stagedFileName = '';
    if (sourceFileInput) sourceFileInput.value = '';
  }

  async function importBulkSources() {
    const content = bulkContent.trim();
    if (!content) {
      setCatalogFeedback('Paste Fshare folder URLs or upload a .txt list first.', true);
      return;
    }
    importingBulk = true;
    catalogNotice = '';
    try {
      const payload: ImportFolderSourcesPayload = { content };
      const res = await api.post<ImportFolderSourcesResult>('/api/catalog/sources/import', payload);
      clearBulkInput();
      await loadCatalogState();
      setCatalogFeedback(
        `Imported ${res.added.toLocaleString()} added · ${res.skipped.toLocaleString()} skipped · ${res.invalid.toLocaleString()} invalid (${res.total.toLocaleString()} total folders).`,
        false,
        true,
      );
    } catch (err) {
      setCatalogFeedback(errorMessageOf(err, 'Bulk folder import failed.'), true, true);
    } finally {
      importingBulk = false;
    }
  }

  async function loadBundledFolderList() {
    loadingBundled = true;
    catalogNotice = '';
    try {
      const payload: ImportFolderSourcesPayload = { use_bundled_default: true };
      const res = await api.post<ImportFolderSourcesResult>('/api/catalog/sources/import', payload);
      await loadCatalogState();
      setCatalogFeedback(
        `Bundled Fshare list loaded: ${res.added.toLocaleString()} added · ${res.skipped.toLocaleString()} already present (${res.total.toLocaleString()} total folders).`,
        false,
        true,
      );
    } catch (err) {
      setCatalogFeedback(
        errorMessageOf(err, 'Bundled fshare_folder_list.txt could not be loaded.'),
        true,
        true,
      );
    } finally {
      loadingBundled = false;
    }
  }

  async function removeSource(source: FolderSourceDto) {
    deletingSourceId = source.source_id;
    try {
      await api.del(`/api/catalog/sources/${encodeURIComponent(source.source_id)}`);
      sources = sources.filter((item) => item.source_id !== source.source_id);
      importedFolderSources.set(sources.length);
      setCatalogFeedback(`Removed source ${source.label} (${source.code}).`, false, true);
    } catch (err) {
      setCatalogFeedback(errorMessageOf(err, `Failed to delete ${source.label}.`), true, true);
    } finally {
      deletingSourceId = null;
    }
  }

  async function triggerSyncNow() {
    startingSync = true;
    catalogNotice = '';
    try {
      await api.post<void>('/api/catalog/sync');
      await loadCatalogState();
      setCatalogFeedback('Catalog sync started in background.', false, true);
    } catch (err) {
      const msg = errorMessageOf(err, 'Failed to start catalog sync.');
      const alreadyRunning =
        (err instanceof ApiError && err.code === 'conflict') ||
        msg.toLowerCase().includes('already running');
      await loadCatalogState();
      if (alreadyRunning) {
        setCatalogFeedback('Catalog sync is already running.', false, true);
      } else {
        setCatalogFeedback(msg, true, true);
      }
    } finally {
      startingSync = false;
    }
  }

  onMount(() => {
    loadCatalogState();
  });
</script>

<div class="sources-layout">
  <aside class="sources-rail" aria-label="Indexer connections">
    <article class="bento-card bento-prowlarr" aria-labelledby="source-prowlarr-title">
      <div class="bento-head prowlarr-head">
        <img class="head-logo" src="/images/integrations/prowlarr.svg" alt="" />
        <h2 id="source-prowlarr-title">PROWLARR</h2>
      </div>
      <div class="card-banner prowlarr-banner">
        <div class="banner-dots" aria-hidden="true"></div>
        <div class="banner-logo-ring">
          <img src="/images/integrations/prowlarr.svg" alt="Prowlarr" />
          <span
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
          <button type="button" class="reload-config" onclick={() => resetProwlarrForm()}>
            Configuration changed elsewhere · Reload
          </button>
        {/if}
        <div class="inline-field">
          <label class="inline-label" for="prowlarr-url">URL</label>
          <input
            id="prowlarr-url"
            class="inline-input-edit mono"
            bind:value={prowlarrUrl}
            placeholder="http://localhost:9696"
            spellcheck="false"
          />
        </div>
        <div class="inline-field">
          <label class="inline-label" for="prowlarr-key">KEY</label>
          <input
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
              onclick={testProwlarr}
            >
              <span class="material-icons" aria-hidden="true">sync_alt</span> VERIFY
            </Button>
          </div>
          <div>
            <Button
              accent="var(--cui-gold)"
              size="sm"
              width="100%"
              loading={savingProwlarr}
              disabled={savingProwlarr ||
                (prowlarrUrl === savedProwlarrUrl && prowlarrApiKey === savedProwlarrApiKey)}
              onclick={saveProwlarr}
            >
              SAVE
            </Button>
          </div>
        </div>
      </div>
    </article>
  </aside>

  <section class="catalog-column" aria-labelledby="source-fshare-title">
    <article class="bento-card bento-fshare">
      <div class="bento-head fshare-head">
        <img class="head-logo" src="/images/logo_fshare.png" alt="" />
        <h2 id="source-fshare-title">FSHARE CATALOG SOURCES</h2>
        <button
          type="button"
          class="icon-refresh-btn"
          title="Refresh catalog status and folder list"
          aria-label="Refresh catalog status and folder list"
          disabled={loadingCatalog}
          onclick={loadCatalogState}
        >
          <span class="material-icons" class:spinning={loadingCatalog} aria-hidden="true">
            refresh
          </span>
        </button>
      </div>

      <div class="fshare-scroll">
        <div class="stats-strip" role="status" aria-live="polite">
          <div class="stat-cell">
            <span class="stat-label">FOLDERS</span>
            <strong class="stat-value">{displayedFolderCount.toLocaleString()}</strong>
          </div>
          <div class="stat-cell">
            <span class="stat-label">INDEXED ITEMS</span>
            <strong class="stat-value">{indexedItemCount.toLocaleString()}</strong>
          </div>
          <div class="stat-cell">
            <span class="stat-label" title={`Last sync: ${formattedLastSync}`}>
              SYNC · {formattedLastSync}
            </span>
            <strong
              class="stat-value status-pill"
              class:syncing={syncStatus?.status === 'syncing'}
              class:failed={syncStatus?.status === 'failed'}
            >
              {syncStateLabel}
            </strong>
          </div>
        </div>

        {#if syncStatus?.last_error}
          <p class="sync-error-banner" role="alert">
            Last sync error: {syncStatus.last_error}
          </p>
        {/if}

        <div class="hero-actions">
          <div class="hero-action-sync">
            <Button
              size="sm"
              variant="primary"
              icon="sync"
              width="100%"
              loading={startingSync}
              disabled={startingSync || syncStatus?.status === 'syncing'}
              onclick={triggerSyncNow}
            >
              {syncStatus?.status === 'syncing' ? 'SYNCING…' : 'SYNC NOW'}
            </Button>
          </div>
          <div class="hero-action-bundled">
            <Button
              size="sm"
              variant="secondary"
              accent="var(--cui-secondary)"
              icon="playlist_add_check"
              width="100%"
              loading={loadingBundled}
              disabled={loadingBundled || importingBulk}
              onclick={loadBundledFolderList}
            >
              LOAD BUNDLED FSHARE FOLDER LIST
            </Button>
          </div>
        </div>

        {#if catalogNotice}
          <p
            class="catalog-feedback"
            class:error={catalogNoticeKind === 'error'}
            class:success={catalogNoticeKind === 'ok'}
            role={catalogNoticeKind === 'error' ? 'alert' : 'status'}
          >
            {catalogNotice}
          </p>
        {/if}

        <form
          class="control-block"
          onsubmit={(event) => {
            event.preventDefault();
            addSingleSource();
          }}
        >
          <div class="section-heading">
            <h3>ADD SINGLE FSHARE FOLDER</h3>
          </div>
          <div class="single-add-grid">
            <input
              id="fshare-single-url"
              class="cyber-input mono"
              aria-label="Fshare folder URL"
              bind:value={singleUrl}
              placeholder={singleUrlPlaceholder}
              disabled={addingSingle}
            />
            <input
              id="fshare-single-label"
              class="cyber-input"
              aria-label="Optional source label"
              bind:value={singleLabel}
              placeholder="Label (optional)"
              disabled={addingSingle}
            />
            <Button
              type="submit"
              size="sm"
              icon="add"
              loading={addingSingle}
              disabled={addingSingle || !singleUrl.trim()}
            >
              ADD
            </Button>
          </div>
        </form>

        <div class="control-block">
          <div class="section-heading">
            <h3>BULK IMPORT (.TXT OR PASTE URLS)</h3>
            <div class="bulk-file-tools">
              {#if stagedFileName}
                <span class="staged-pill">{stagedFileName}</span>
              {/if}
              <Button
                size="sm"
                variant="ghost"
                icon="upload_file"
                disabled={importingBulk}
                onclick={() => sourceFileInput?.click()}
              >
                UPLOAD .TXT
              </Button>
              <input
                bind:this={sourceFileInput}
                class="sr-only"
                type="file"
                aria-label="Upload Fshare folder list text file"
                accept=".txt,text/plain"
                onchange={(event) => stageSourceFile(event.currentTarget.files)}
              />
            </div>
          </div>
          <textarea
            id="fshare-bulk-urls"
            class="cyber-textarea mono"
            rows="3"
            aria-label="Bulk Fshare folder URLs"
            bind:value={bulkContent}
            placeholder="# One Fshare folder URL per line&#10;https://www.fshare.vn/folder/11P7OGZDLJNG"
            disabled={importingBulk}></textarea>
          <div class="bulk-actions">
            {#if bulkContent.trim()}
              <Button size="sm" variant="ghost" disabled={importingBulk} onclick={clearBulkInput}>
                CLEAR
              </Button>
            {/if}
            <Button
              size="sm"
              accent="var(--cui-primary)"
              icon="file_upload"
              loading={importingBulk}
              disabled={importingBulk || !bulkContent.trim()}
              onclick={importBulkSources}
            >
              IMPORT BULK URLS
            </Button>
          </div>
        </div>

        <div class="sources-list-section">
          <div class="section-heading">
            <h3>
              CONFIGURED SOURCES ({filteredSources.length.toLocaleString()}{#if filterQuery.trim()}
                / {sources.length.toLocaleString()}{/if})
            </h3>
            <input
              id="fshare-source-filter"
              class="cyber-input filter-input"
              aria-label="Filter configured Fshare sources"
              bind:value={filterQuery}
              oninput={() => {
                visibleCount = INITIAL_VISIBLE_SOURCES;
              }}
              placeholder="Filter label or code…"
            />
          </div>

          {#if loadingCatalog && sources.length === 0}
            <p class="empty-sources" role="status">Loading configured folder sources…</p>
          {:else if sources.length === 0}
            <div class="empty-sources">
              <p>No Fshare folder sources configured yet.</p>
              <small>
                Click <strong>Load Bundled Fshare Folder List</strong> above to import the 6,178 curated
                folders in one click, or add your own folder URLs.
              </small>
            </div>
          {:else if filteredSources.length === 0}
            <p class="empty-sources">No configured sources match "{filterQuery.trim()}".</p>
          {:else}
            <ul class="source-rows" aria-label="Configured Fshare folder sources">
              {#each visibleSources as source (source.source_id)}
                <li class="source-row">
                  <div class="source-meta">
                    <div class="source-title-line">
                      <strong class="source-label">{source.label}</strong>
                      <span class="source-code mono">{source.code}</span>
                    </div>
                    <a
                      class="source-url mono"
                      href={source.url}
                      target="_blank"
                      rel="noreferrer external"
                    >
                      {source.url}
                    </a>
                  </div>
                  <button
                    type="button"
                    class="delete-source-btn"
                    title={`Delete ${source.label}`}
                    aria-label={`Delete source ${source.label}`}
                    disabled={deletingSourceId === source.source_id}
                    onclick={() => removeSource(source)}
                  >
                    <span class="material-icons" aria-hidden="true">delete_outline</span>
                  </button>
                </li>
              {/each}
            </ul>

            {#if filteredSources.length > visibleCount}
              <div class="show-more-bar">
                <Button
                  size="sm"
                  variant="ghost"
                  width="100%"
                  onclick={() => {
                    visibleCount += VISIBLE_STEP;
                  }}
                >
                  SHOW MORE ({(filteredSources.length - visibleCount).toLocaleString()} REMAINING)
                </Button>
              </div>
            {/if}
          {/if}
        </div>
      </div>
    </article>
  </section>

  <section class="sources-main" aria-label="Stremio addons">
    <StremioAddonsSettings />
  </section>
</div>

<style>
  .sources-layout {
    display: grid;
    grid-template-columns: minmax(220px, 22fr) minmax(390px, 47fr) minmax(280px, 31fr);
    align-items: stretch;
    gap: var(--cui-space-md);
    height: 100%;
    min-height: 0;
    overflow: hidden;
  }

  .sources-rail,
  .catalog-column,
  .sources-main {
    display: flex;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
  }

  .sources-main {
    overflow: hidden;
    contain: size;
  }

  .bento-card {
    display: flex;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
    background: var(--cui-glass);
    border: 1px solid var(--cui-glass-border);
    box-shadow: var(--cui-shadow-glass);
  }

  .bento-fshare {
    height: 100%;
  }

  .bento-head {
    position: relative;
    display: flex;
    align-items: center;
    gap: var(--cui-space-xs);
    padding: 0.55rem 0.75rem;
    overflow: hidden;
    border-bottom: 1px solid var(--cui-glass-border);
    font-family: var(--cui-font-mono);
  }

  .prowlarr-head {
    background: linear-gradient(
      90deg,
      color-mix(in srgb, var(--cui-gold) 14%, transparent),
      transparent 75%
    );
  }

  .fshare-head {
    background: linear-gradient(
      90deg,
      color-mix(in srgb, var(--cui-primary) 14%, transparent),
      transparent 75%
    );
  }

  .bento-head::after,
  .banner-dots {
    content: '';
    position: absolute;
    inset: 0;
    background-image: radial-gradient(circle, var(--cui-primary) 1px, transparent 1px);
    background-size: 8px 8px;
    opacity: 0.035;
    pointer-events: none;
    mask-image: linear-gradient(to left, var(--cui-surface-0) 0%, transparent 70%);
    -webkit-mask-image: linear-gradient(to left, var(--cui-surface-0) 0%, transparent 70%);
  }

  .bento-head > * {
    position: relative;
    z-index: 1;
  }

  .bento-head h2 {
    flex: 1;
    margin: 0;
    color: var(--cui-text-primary);
    font-size: var(--cui-text-xs);
    font-weight: 800;
    letter-spacing: 0.1em;
  }

  .head-logo {
    width: 20px;
    height: 20px;
    object-fit: contain;
  }

  .icon-refresh-btn {
    display: grid;
    place-items: center;
    width: var(--cui-touch-min);
    height: var(--cui-touch-min);
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-input-bg);
    color: var(--cui-text-secondary);
    cursor: pointer;
    transition:
      color var(--cui-duration-fast) var(--cui-ease-standard),
      border-color var(--cui-duration-fast) var(--cui-ease-standard);
  }

  .icon-refresh-btn:hover:not(:disabled) {
    color: var(--cui-primary);
    border-color: var(--cui-glass-border-active);
  }

  .icon-refresh-btn:disabled {
    opacity: 0.45;
    cursor: not-allowed;
  }

  .icon-refresh-btn .material-icons {
    font-size: 1rem;
  }

  .spinning {
    animation: spin 0.8s linear infinite;
  }

  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }

  /* ── Prowlarr card ── */
  .card-banner {
    position: relative;
    display: flex;
    align-items: center;
    justify-content: center;
    height: 68px;
    flex-shrink: 0;
  }

  .prowlarr-banner {
    background: linear-gradient(
      135deg,
      color-mix(in srgb, var(--cui-gold) 15%, transparent),
      color-mix(in srgb, var(--cui-surface-2) 70%, transparent)
    );
  }

  .banner-logo-ring {
    position: relative;
    z-index: 1;
    display: grid;
    place-items: center;
    width: 46px;
    height: 46px;
  }

  .banner-logo-ring > img {
    width: 42px;
    height: 42px;
    object-fit: contain;
    filter: drop-shadow(0 0 10px color-mix(in srgb, var(--cui-gold) 55%, transparent));
  }

  .banner-status-dot {
    position: absolute;
    right: -3px;
    bottom: -3px;
    width: 11px;
    height: 11px;
    border: 2px solid var(--cui-surface-1);
    border-radius: var(--cui-radius-full);
    background: var(--cui-text-tertiary);
  }

  .banner-status-dot.active {
    background: var(--cui-success);
    box-shadow: 0 0 8px color-mix(in srgb, var(--cui-success) 80%, transparent);
  }

  .banner-status-dot.unreachable {
    background: var(--cui-danger);
    box-shadow: 0 0 8px color-mix(in srgb, var(--cui-danger) 80%, transparent);
  }

  .reload-config {
    width: fit-content;
    padding: 0.3rem 0;
    border: 0;
    background: none;
    color: var(--cui-gold);
    font-size: var(--cui-text-xs);
    text-align: left;
    cursor: pointer;
  }

  .bento-body {
    display: flex;
    flex: 1;
    min-height: 0;
    flex-direction: column;
    padding: 0.65rem 0.85rem 0.85rem;
  }

  .inline-field {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: 0.3rem;
    padding: 0.5rem 0;
    border-bottom: 1px solid var(--cui-glass-border);
  }

  .inline-label {
    color: var(--cui-text-tertiary);
    font: 700 0.7rem/1 var(--cui-font-mono);
    letter-spacing: 0.1em;
  }

  .inline-input-edit {
    min-width: 0;
    min-height: 36px;
    padding: 0.35rem 0.5rem;
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-input-bg);
    color: var(--cui-text-primary);
    font-size: var(--cui-text-xs);
  }

  .inline-input-edit:focus-visible {
    outline: 2px solid var(--cui-primary);
    outline-offset: 1px;
    border-color: var(--cui-primary);
  }

  .compact-actions {
    display: flex;
    gap: 0.45rem;
    margin-top: 0.75rem;
  }

  .compact-actions > div:first-child {
    flex: 4;
  }

  .compact-actions > div:last-child {
    flex: 6;
  }

  /* ── Fshare Catalog Panel ── */
  .fshare-scroll {
    display: flex;
    flex: 1;
    min-height: 0;
    flex-direction: column;
    gap: var(--cui-space-sm);
    padding: 0.75rem 0.85rem;
    overflow-y: auto;
  }

  .stats-strip {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 1px;
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-glass-border);
  }

  .stat-cell {
    display: flex;
    flex-direction: column;
    gap: 0.25rem;
    padding: 0.55rem 0.65rem;
    background: var(--cui-surface-1);
  }

  .stat-label {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--cui-text-tertiary);
    font: 700 0.64rem/1.1 var(--cui-font-mono);
    letter-spacing: 0.08em;
  }

  .stat-value {
    color: var(--cui-text-primary);
    font: 800 0.95rem/1.1 var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
  }

  .status-pill {
    color: var(--cui-secondary);
  }

  .status-pill.syncing {
    color: var(--cui-primary);
  }

  .status-pill.failed {
    color: var(--cui-danger);
  }

  .sync-error-banner {
    margin: 0;
    padding: 0.5rem 0.65rem;
    border: 1px solid color-mix(in srgb, var(--cui-danger) 45%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-danger) 10%, var(--cui-surface-1));
    color: var(--cui-danger);
    font-size: var(--cui-text-xs);
  }

  .hero-actions {
    display: flex;
    flex-wrap: wrap;
    gap: var(--cui-space-xs);
  }

  .hero-action-sync {
    flex: 1 1 132px;
    display: flex;
  }

  .hero-action-bundled {
    flex: 2 1 285px;
    display: flex;
  }

  .catalog-feedback {
    margin: 0;
    padding: 0.45rem 0.65rem;
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-surface-1);
    color: var(--cui-text-secondary);
    font-size: var(--cui-text-xs);
    line-height: 1.4;
  }

  .catalog-feedback.success {
    border-color: color-mix(in srgb, var(--cui-secondary) 40%, var(--cui-glass-border));
    color: var(--cui-secondary);
  }

  .catalog-feedback.error {
    border-color: color-mix(in srgb, var(--cui-danger) 45%, var(--cui-glass-border));
    color: var(--cui-danger);
  }

  .control-block {
    display: flex;
    flex-direction: column;
    gap: 0.45rem;
    padding: 0.65rem;
    border: 1px solid var(--cui-glass-border);
    background: color-mix(in srgb, var(--cui-surface-1) 80%, transparent);
  }

  .section-heading {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--cui-space-xs);
  }

  .section-heading h3 {
    margin: 0;
    color: var(--cui-text-secondary);
    font: 800 0.68rem/1.2 var(--cui-font-mono);
    letter-spacing: 0.08em;
  }

  .single-add-grid {
    display: grid;
    grid-template-columns: minmax(0, 1.6fr) minmax(110px, 1fr) auto;
    gap: 0.45rem;
    align-items: center;
  }

  .cyber-input,
  .cyber-textarea {
    min-width: 0;
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-input-bg);
    color: var(--cui-text-primary);
    font-family: var(--cui-font-body);
    font-size: var(--cui-text-xs);
    transition: border-color var(--cui-duration-fast) var(--cui-ease-standard);
  }

  .cyber-input {
    height: 36px;
    padding: 0 0.65rem;
  }

  .cyber-textarea {
    width: 100%;
    padding: 0.5rem 0.65rem;
    resize: vertical;
    line-height: 1.45;
  }

  .cyber-input:focus-visible,
  .cyber-textarea:focus-visible {
    border-color: var(--cui-glass-border-active);
    outline: 2px solid var(--cui-primary);
    outline-offset: 1px;
  }

  .bulk-file-tools {
    display: flex;
    align-items: center;
    gap: 0.45rem;
  }

  .staged-pill {
    padding: 0.2rem 0.45rem;
    border: 1px solid color-mix(in srgb, var(--cui-primary) 40%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-primary) 10%, transparent);
    color: var(--cui-primary);
    font: 700 0.65rem/1 var(--cui-font-mono);
  }

  .bulk-actions {
    display: flex;
    justify-content: flex-end;
    gap: 0.45rem;
  }

  .sources-list-section {
    display: flex;
    flex: 1;
    min-height: 160px;
    flex-direction: column;
    gap: 0.5rem;
    padding: 0.65rem;
    border: 1px solid var(--cui-glass-border);
    background: color-mix(in srgb, var(--cui-surface-1) 65%, transparent);
  }

  .filter-input {
    width: 180px;
    max-width: 100%;
    height: 30px;
  }

  .empty-sources {
    margin: auto 0;
    padding: 1rem 0.5rem;
    text-align: center;
    color: var(--cui-text-secondary);
    font-size: var(--cui-text-xs);
    line-height: 1.5;
  }

  .empty-sources p {
    margin: 0 0 0.3rem;
    color: var(--cui-text-primary);
  }

  .empty-sources small {
    color: var(--cui-text-tertiary);
  }

  .source-rows {
    display: flex;
    flex-direction: column;
    gap: 0.35rem;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .source-row {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto;
    align-items: center;
    gap: 0.5rem;
    padding: 0.45rem 0.6rem;
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-surface-1);
    transition: background var(--cui-duration-fast) var(--cui-ease-standard);
  }

  .source-row:hover {
    background: var(--cui-surface-hover);
  }

  .source-meta {
    display: flex;
    min-width: 0;
    flex-direction: column;
    gap: 0.15rem;
  }

  .source-title-line {
    display: flex;
    align-items: center;
    gap: 0.45rem;
    min-width: 0;
  }

  .source-label {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--cui-text-primary);
    font-size: var(--cui-text-xs);
  }

  .source-code {
    flex-shrink: 0;
    padding: 0.1rem 0.35rem;
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-surface-2);
    color: var(--cui-primary);
    font-size: 0.65rem;
  }

  .source-url {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--cui-text-tertiary);
    font-size: 0.68rem;
    text-decoration: none;
  }

  .source-url:hover {
    color: var(--cui-primary);
    text-decoration: underline;
  }

  .delete-source-btn {
    display: grid;
    place-items: center;
    width: var(--cui-touch-min);
    height: var(--cui-touch-min);
    border: 1px solid transparent;
    background: transparent;
    color: var(--cui-text-tertiary);
    cursor: pointer;
    transition:
      color var(--cui-duration-fast) var(--cui-ease-standard),
      border-color var(--cui-duration-fast) var(--cui-ease-standard),
      background var(--cui-duration-fast) var(--cui-ease-standard);
  }

  .delete-source-btn:hover:not(:disabled) {
    border-color: color-mix(in srgb, var(--cui-danger) 50%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-danger) 12%, transparent);
    color: var(--cui-danger);
  }

  .delete-source-btn:disabled {
    opacity: 0.4;
    cursor: not-allowed;
  }

  .delete-source-btn .material-icons {
    font-size: 1rem;
  }

  .show-more-bar {
    padding-top: 0.35rem;
  }

  .mono {
    font-family: var(--cui-font-mono);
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

  @media (max-width: 1200px) {
    .sources-layout {
      grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
      height: auto;
      overflow-y: auto;
    }

    .catalog-column {
      grid-column: 1 / -1;
      order: -1;
    }
  }

  @media (max-width: 900px) {
    .sources-layout {
      grid-template-columns: 1fr;
      height: auto;
      overflow: visible;
    }

    .sources-main {
      overflow: visible;
      contain: none;
    }
  }

  @media (max-width: 640px) {
    .stats-strip,
    .single-add-grid {
      grid-template-columns: 1fr;
    }

    .filter-input {
      width: 100%;
    }
  }
</style>
