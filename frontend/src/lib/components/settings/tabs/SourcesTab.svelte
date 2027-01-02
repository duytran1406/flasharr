<!-- Lucian UX/UI Prompt #389 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#389 -->
<!-- Lucian UX/UI Prompt #244 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#244 -->
<script lang="ts">
  import {
    Globe,
    Blocks,
    Youtube,
    CircleAlert,
    CircleCheck,
    FileUp,
    FolderHeart,
    ListChecks,
    Network,
    Puzzle,
    RefreshCw,
    SlidersHorizontal,
    Trash2,
    TriangleAlert,
    X,
  } from 'lucide-svelte';
  import { onDestroy, onMount } from 'svelte';
  import { SvelteDate } from 'svelte/reactivity';
  import { get as getStore } from 'svelte/store';
  import { Badge, Button, Modal } from '@media-set/core-ui';
  import ExpandingPanels, {
    type ExpandingPanelItem,
  } from '$lib/components/ui/ExpandingPanels.svelte';
  import FormErrorSummary from '$lib/components/ui/FormErrorSummary.svelte';
  import {
    prefersReducedMotion,
    scrollAndFocusField,
    triggerShakeFields,
    type ValidationSummaryItem,
  } from '$lib/components/ui/formValidation';
  import { serviceUrl } from '$lib/components/settings/pluginForm';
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
  import WebStreamSourcesPanel from '$lib/components/settings/sources/WebStreamSourcesPanel.svelte';
  import NuvioPluginsPanel from '$lib/components/settings/sources/NuvioPluginsPanel.svelte';
  import YouTubeSourcePanel from '$lib/components/settings/sources/YouTubeSourcePanel.svelte';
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
    requestedPanelId?: string | null;
  }

  let {
    integrationStatusValue,
    folderImportedSourceCountValue = 0,
    savedFolderSourceUrl = '',
    requestedPanelId = null,
  }: Props = $props();

  const INITIAL_VISIBLE_SOURCES = 50;
  const VISIBLE_STEP = 100;
  const MAX_TXT_FILE_BYTES = 2 * 1024 * 1024;

  // ── Modal state ──
  let showFshareModal = $state(false);
  let showProwlarrModal = $state(false);

  // ── Prowlarr connection state ──
  let prowlarrUrl = $state('http://localhost:9696');
  let prowlarrApiKey = $state('');
  let savedProwlarrUrl = $state('');
  let savedProwlarrApiKey = $state('');
  let prowlarrChangedElsewhere = $state(false);
  let testingProwlarr = $state(false);
  let savingProwlarr = $state(false);
  let prowlarrHydrated = $state(false);
  let prowlarrFeedback = $state('');
  let prowlarrError = $state('');
  let prowlarrTried = $state(false);
  let prowlarrFieldErrors = $state<Record<string, string>>({});
  let prowlarrSummaryKeys = $state<string[]>([]);
  let prowlarrShakingKeys = $state<string[]>([]);
  let stopProwlarrShake = () => {};
  let prowlarrFocusTimer: ReturnType<typeof setTimeout> | null = null;

  function validateProwlarrForm(): Record<string, string> {
    const errs: Record<string, string> = {};
    if (!prowlarrUrl.trim()) {
      errs.url = 'Enter the Prowlarr server URL.';
    } else if (!serviceUrl(prowlarrUrl, 9696)) {
      errs.url = 'Enter a host, IP:port, or valid HTTP(S) URL.';
    }
    if (!prowlarrApiKey.trim()) {
      errs.api_key = 'Enter your Prowlarr API key.';
    }
    return errs;
  }

  function applyProwlarrValidation(errs: Record<string, string>) {
    prowlarrTried = true;
    prowlarrFieldErrors = errs;
    const keys = Object.keys(errs);
    prowlarrSummaryKeys = [...new Set([...prowlarrSummaryKeys, ...keys])];
    stopProwlarrShake();
    stopProwlarrShake = triggerShakeFields(keys, (next) => (prowlarrShakingKeys = next));
    if (prowlarrFocusTimer) clearTimeout(prowlarrFocusTimer);
    if (keys.length > 0) {
      const firstId = keys[0] === 'url' ? 'prowlarr-url' : 'prowlarr-key';
      prowlarrFocusTimer = setTimeout(
        () => {
          prowlarrFocusTimer = null;
          scrollAndFocusField(firstId);
        },
        prefersReducedMotion() ? 0 : 200,
      );
    }
  }

  function revalidateProwlarr() {
    if (!prowlarrTried) return;
    prowlarrFieldErrors = validateProwlarrForm();
  }

  const prowlarrSummaryItems = $derived<ValidationSummaryItem[]>(
    prowlarrSummaryKeys.map((key) => ({
      key,
      fieldId: key === 'url' ? 'prowlarr-url' : 'prowlarr-key',
      label: key === 'url' ? 'Server URL' : 'API Key',
      message: prowlarrFieldErrors[key] ?? '',
      fixed: !prowlarrFieldErrors[key],
    })),
  );

  onDestroy(() => {
    stopProwlarrShake();
    if (prowlarrFocusTimer) clearTimeout(prowlarrFocusTimer);
  });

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

  function openProwlarrEditor() {
    resetProwlarrForm();
    prowlarrFeedback = '';
    prowlarrError = '';
    prowlarrTried = false;
    prowlarrFieldErrors = {};
    prowlarrSummaryKeys = [];
    prowlarrShakingKeys = [];
    showProwlarrModal = true;
  }

  async function testProwlarr() {
    const errs = validateProwlarrForm();
    if (showProwlarrModal && Object.keys(errs).length > 0) {
      applyProwlarrValidation(errs);
      return;
    }
    testingProwlarr = true;
    prowlarrFeedback = '';
    prowlarrError = '';
    const result = await systemStore.testProwlarrConnection({
      enabled: true,
      url: prowlarrUrl,
      api_key: prowlarrApiKey,
      limit: 50,
    });
    const message = result.message || (result.success ? 'Prowlarr connected.' : 'Prowlarr failed.');
    if (result.success) {
      prowlarrFeedback = message;
      prowlarrSummaryKeys = [];
      toasts.success(message);
    } else {
      prowlarrError = message;
      toasts.error(message);
    }
    testingProwlarr = false;
  }

  async function saveProwlarr() {
    const errs = validateProwlarrForm();
    if (Object.keys(errs).length > 0) {
      applyProwlarrValidation(errs);
      return;
    }
    savingProwlarr = true;
    prowlarrFeedback = '';
    prowlarrError = '';
    prowlarrFieldErrors = {};
    prowlarrSummaryKeys = [];
    const result = await systemStore.saveProwlarrSettings({
      enabled: true,
      url: prowlarrUrl,
      api_key: prowlarrApiKey,
      limit: 50,
    });
    savingProwlarr = false;
    const message =
      result.message || (result.success ? 'Prowlarr settings saved.' : 'Failed to save Prowlarr.');
    if (result.success) {
      resetProwlarrForm();
      showProwlarrModal = false;
      toasts.success(message);
    } else {
      prowlarrError = message;
      toasts.error(message);
    }
  }

  // ── Fshare catalog sources & Sync state ──
  let sources = $state<FolderSourceDto[]>([]);
  let syncStatus = $state<SyncStatusDto | null>(null);
  let loadingCatalog = $state(false);
  let catalogHydrated = $state(false);

  let singleUrl = $state('');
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

  let syncBadgeVariant = $derived.by(() => {
    const raw = syncStatus?.status ?? 'idle';
    if (raw === 'syncing') return 'primary' as const;
    if (raw === 'failed') return 'danger' as const;
    return displayedFolderCount > 0 ? ('success' as const) : ('grey' as const);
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

  let prowlarrStatusState = $derived(
    integrationStatusKind(integrationStatusValue.prowlarr, testingProwlarr || savingProwlarr),
  );
  let prowlarrStatusText = $derived(
    integrationStatusLabel(integrationStatusValue.prowlarr, testingProwlarr || savingProwlarr),
  );

  function singleLineText(raw: string): string {
    return raw.replace(/\s+/g, ' ').trim();
  }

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
      const payload: AddFolderSourceRequest = {
        url,
        label: null,
      };
      const created = await api.post<FolderSourceDto>('/api/catalog/sources', payload);
      singleUrl = '';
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
    setCatalogFeedback(`Staged ${file.name} — click Import .txt to apply.`, false);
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
      setCatalogFeedback('Upload a .txt folder list first.', true);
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
        `Imported ${res.added.toLocaleString()} added · ${res.skipped.toLocaleString()} skipped (${res.total.toLocaleString()} total folders).`,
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
        `Bundled list loaded: ${res.added.toLocaleString()} added · ${res.total.toLocaleString()} total folders.`,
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
    void loadCatalogState();
  });

  const sourcePanels = $derived<ExpandingPanelItem[]>([
    {
      id: 'prowlarr',
      title: 'Prowlarr',
      summary:
        'Query your external Prowlarr server across all enabled torrent and Usenet indexers.',
      statusText: prowlarrStatusText,
      accent: '#f97316',
      bg: 'radial-gradient(70% 60% at 15% 0%, color-mix(in srgb, #f97316 8%, transparent), transparent 70%)',
    },
    {
      id: 'fshare',
      title: 'Fshare',
      summary:
        'Sync curated Vietnamese Fshare folders for fast direct HTTPS discovery and grabbing.',
      statusText: `${displayedFolderCount.toLocaleString()} folders`,
      accent: '#ef5350',
      bg: 'radial-gradient(70% 60% at 15% 0%, color-mix(in srgb, #ef5350 7%, transparent), transparent 70%)',
    },
    {
      id: 'stremio',
      title: 'Stremio',
      summary: 'Manage Stremio stream and catalog addons.',
      statusText: 'Addons',
      accent: '#9966CC',
      bg: 'radial-gradient(70% 60% at 15% 0%, color-mix(in srgb, #9966CC 8%, transparent), transparent 70%)',
    },
    {
      id: 'web-stream',
      title: 'Web Stream Sources',
      summary: 'Configure authorized public JSON stream endpoints and encrypted credentials.',
      statusText: 'JSON APIs',
      accent: '#22d3ee',
      bg: 'radial-gradient(70% 60% at 15% 0%, color-mix(in srgb, #22d3ee 8%, transparent), transparent 70%)',
    },
    {
      id: 'nuvio',
      title: 'Nuvio',
      summary: 'Manage trusted plugin manifests in a bounded sandbox.',
      statusText: 'Plugins',
      accent: '#34d399',
      bg: 'radial-gradient(70% 60% at 15% 0%, color-mix(in srgb, #34d399 8%, transparent), transparent 70%)',
    },
    {
      id: 'youtube',
      title: 'YouTube',
      summary: 'Configure official YouTube Data API access. Stream-only playback.',
      statusText: 'Stream only',
      accent: '#fb7185',
      bg: 'radial-gradient(70% 60% at 15% 0%, color-mix(in srgb, #fb7185 8%, transparent), transparent 70%)',
    },
  ]);
</script>

<div class="sources-expanding-wrap">
  <ExpandingPanels
    items={sourcePanels}
    ariaLabel="Source connections and addons"
    initialActiveId={requestedPanelId ?? 'stremio'}
    requestedActiveId={requestedPanelId}
    fillHeight
    headerVariant="banner"
  >
    {#snippet panelIcon(panelId, isOpen)}
      {#if panelId === 'prowlarr'}
        <img class="panel-app-logo" src="/images/integrations/prowlarr.svg" alt="" />
      {:else if panelId === 'fshare'}
        <img class="panel-app-logo" src="/images/logo_fshare.png" alt="" />
      {:else if panelId === 'stremio'}
        <Puzzle size={isOpen ? 26 : 30} aria-hidden="true" />
      {:else if panelId === 'web-stream'}
        <Globe size={isOpen ? 26 : 24} aria-hidden="true" />
      {:else if panelId === 'nuvio'}
        <Blocks size={isOpen ? 26 : 24} aria-hidden="true" />
      {:else if panelId === 'youtube'}
        <Youtube size={isOpen ? 26 : 24} aria-hidden="true" />
      {/if}
    {/snippet}

    {#snippet panelContent(panelId)}
      {#if panelId === 'prowlarr'}
        <div class="sources-workspace">
          <article class="sub-card stretch-card" aria-labelledby="source-prowlarr-title">
            <div class="sub-card-head">
              <Network size={16} aria-hidden="true" />
              <h3 id="source-prowlarr-title">Connection &amp; Telemetry</h3>
              <div class="sub-card-head-end">
                <Badge
                  variant={prowlarrStatusState === 'connected'
                    ? 'success'
                    : prowlarrStatusState === 'unreachable'
                      ? 'danger'
                      : 'grey'}
                  size="xs"
                  noDot={prowlarrStatusState !== 'connected'}
                >
                  {prowlarrStatusText}
                </Badge>
              </div>
            </div>
            <div class="bento-body">
              <div class="kv-stack">
                <div class="kv-row">
                  <span>Host URL</span>
                  <strong class="mono kv-value" title={savedProwlarrUrl || prowlarrUrl}>
                    {savedProwlarrUrl || prowlarrUrl || 'http://localhost:9696'}
                  </strong>
                </div>
                <div class="kv-row">
                  <span>Authentication</span>
                  <strong>{savedProwlarrApiKey ? 'API Key Set' : 'Key Not Set'}</strong>
                </div>
                <div class="kv-row">
                  <span>Connection</span>
                  <Badge
                    variant={prowlarrStatusState === 'connected'
                      ? 'success'
                      : prowlarrStatusState === 'unreachable'
                        ? 'danger'
                        : 'grey'}
                    size="xs"
                    noDot={prowlarrStatusState !== 'connected'}
                  >
                    {prowlarrStatusText}
                  </Badge>
                </div>
              </div>

              <div class="tile-footer">
                {#if savedProwlarrApiKey}
                  <Button
                    size="sm"
                    variant="primary"
                    accent="var(--cui-primary)"
                    loading={testingProwlarr}
                    disabled={testingProwlarr || savingProwlarr}
                    onclick={testProwlarr}
                    ><Network size={16} aria-hidden="true" />
                    Test
                  </Button>
                {/if}
                <Button
                  size="sm"
                  variant="primary"
                  accent="var(--cui-warning)"
                  onclick={openProwlarrEditor}
                  ><SlidersHorizontal size={16} aria-hidden="true" />
                  Configure
                </Button>
              </div>
            </div>
          </article>

          <section class="sub-card stretch-card" aria-label="Indexer bridge overview">
            <div class="sub-card-head">
              <Network size={16} aria-hidden="true" />
              <h3>Indexer Bridge Overview</h3>
            </div>
            <p class="overview-copy">
              Routes Smart Search and Library Ops queries across all enabled Torznab and Newznab
              indexers configured in Prowlarr.
            </p>
            <div class="kv-stack">
              <div class="kv-row">
                <span>URL format</span>
                <span class="mono">IP:9696 or HTTP(S)</span>
              </div>
              <div class="kv-row">
                <span>Result limit</span>
                <span class="mono">50 / query</span>
              </div>
              <div class="kv-row">
                <span>Status</span>
                <strong>{savedProwlarrApiKey ? 'Ready' : 'Needs API Key'}</strong>
              </div>
            </div>
          </section>
        </div>
      {:else if panelId === 'fshare'}
        <div class="sources-workspace">
          <article class="sub-card stretch-card" aria-labelledby="source-fshare-title">
            <div class="sub-card-head">
              <FolderHeart size={16} aria-hidden="true" />
              <h3 id="source-fshare-title">Catalog Sync &amp; Status</h3>
              <div class="sub-card-head-end tile-top-right">
                <Badge
                  variant={syncBadgeVariant}
                  text={syncStateLabel}
                  size="xs"
                  noDot={syncBadgeVariant === 'grey'}
                />
                <button
                  type="button"
                  class="icon-refresh-btn"
                  title="Refresh catalog status"
                  aria-label="Refresh catalog status and folder list"
                  disabled={loadingCatalog}
                  onclick={loadCatalogState}
                >
                  <span class:spinning={loadingCatalog}
                    ><RefreshCw size={16} aria-hidden="true" /></span
                  >
                </button>
              </div>
            </div>
            <div class="bento-body fshare-body">
              <div class="kpi-grid-3" role="status" aria-live="polite">
                <div class="kpi-cell">
                  <small>Folders</small>
                  <b>{displayedFolderCount.toLocaleString()}</b>
                </div>
                <div class="kpi-cell">
                  <small>Indexed</small>
                  <b>{indexedItemCount.toLocaleString()}</b>
                </div>
                <div class="kpi-cell">
                  <small>Last Sync</small>
                  <b class="kpi-date">{formattedLastSync}</b>
                </div>
              </div>

              {#if syncStatus?.last_error}
                <div class="tile-error-bar" role="alert" title={syncStatus.last_error}>
                  <CircleAlert size={16} aria-hidden="true" />
                  <span>{singleLineText(syncStatus.last_error)}</span>
                </div>
              {/if}

              <div class="tile-footer">
                <Button
                  size="sm"
                  variant="primary"
                  accent="var(--cui-secondary)"
                  loading={startingSync}
                  disabled={startingSync || syncStatus?.status === 'syncing'}
                  onclick={triggerSyncNow}
                  ><RefreshCw size={16} aria-hidden="true" />
                  {syncStatus?.status === 'syncing' ? 'Syncing…' : 'Sync Catalog'}
                </Button>
                <Button
                  size="sm"
                  variant="primary"
                  accent="var(--cui-danger)"
                  onclick={() => {
                    showFshareModal = true;
                  }}
                  ><FolderHeart size={16} aria-hidden="true" />
                  Manage Folders ({displayedFolderCount.toLocaleString()})
                </Button>
              </div>
            </div>
          </article>

          <section class="sub-card stretch-card" aria-label="Catalog folders preview">
            <div class="sub-card-head">
              <FolderHeart size={16} aria-hidden="true" />
              <h3>Catalog Folders Preview</h3>
            </div>
            {#if sources.length > 0}
              <ul class="preview-folder-list">
                {#each sources.slice(0, 6) as folder (folder.source_id)}
                  <li class="preview-folder-row">
                    <strong title={folder.label}>{folder.label}</strong>
                    <span class="source-code mono">{folder.code}</span>
                  </li>
                {/each}
              </ul>
              <div class="tile-footer">
                <Button
                  size="sm"
                  variant="primary"
                  accent="var(--cui-primary)"
                  onclick={() => {
                    showFshareModal = true;
                  }}
                >
                  View all ({displayedFolderCount.toLocaleString()})
                </Button>
              </div>
            {:else}
              <p class="overview-copy">
                No Fshare folders loaded yet. Import the curated Vietnamese &amp; 4K bundle to start
                discovering direct HTTPS releases.
              </p>
              <div class="tile-footer">
                <Button
                  size="sm"
                  variant="primary"
                  accent="var(--cui-secondary)"
                  loading={loadingBundled}
                  disabled={loadingBundled || importingBulk}
                  onclick={loadBundledFolderList}
                  ><ListChecks size={16} aria-hidden="true" />
                  Load Bundled List
                </Button>
              </div>
            {/if}
          </section>
        </div>
      {:else if panelId === 'stremio'}
        <div class="sources-main"><StremioAddonsSettings embeddedInBanner /></div>
      {:else if panelId === 'web-stream'}
        <div id="source-web-stream-title" class="sources-main">
          <WebStreamSourcesPanel embeddedInBanner />
        </div>
      {:else if panelId === 'nuvio'}
        <div id="source-nuvio-title" class="sources-main">
          <NuvioPluginsPanel embeddedInBanner />
        </div>
      {:else if panelId === 'youtube'}
        <div id="source-youtube-title" class="sources-main">
          <YouTubeSourcePanel embeddedInBanner />
        </div>
      {/if}
    {/snippet}
  </ExpandingPanels>
</div>
<!-- Modal 1: Manage Fshare catalog sources -->
<Modal
  open={showFshareModal}
  onClose={() => {
    showFshareModal = false;
  }}
  maxWidth="720px"
  accent="var(--cui-primary)"
  ariaLabel="Manage Fshare catalog sources"
>
  {#snippet header()}
    <div class="modal-title-wrap">
      <img class="tile-logo" src="/images/logo_fshare.png" alt="" />
      <div>
        <h3>Fshare catalog sources</h3>
        <p class="modal-subtitle">
          Add individual Fshare folder URLs, import a <code>.txt</code> list, or load the bundled curated
          folder catalog.
        </p>
      </div>
    </div>
    <button
      type="button"
      class="close-btn"
      aria-label="Close Fshare catalog dialog"
      onclick={() => {
        showFshareModal = false;
      }}
    >
      <X size={18} aria-hidden="true" />
    </button>
  {/snippet}

  <div class="fshare-modal-body">
    <div class="pill-strip">
      <span class="metric-pill">
        <span class="pill-key">Folders</span>
        <strong>{displayedFolderCount.toLocaleString()}</strong>
      </span>
      <span class="metric-pill">
        <span class="pill-key">Indexed Items</span>
        <strong>{indexedItemCount.toLocaleString()}</strong>
      </span>
      <span class="metric-pill">
        <span class="pill-key">Status</span>
        <strong>{syncStateLabel} · {formattedLastSync}</strong>
      </span>
    </div>

    {#if catalogNotice && catalogNoticeKind === 'error'}
      <div class="tile-error-bar" role="alert">
        <TriangleAlert size={16} aria-hidden="true" />
        <span>{singleLineText(catalogNotice)}</span>
        <button
          type="button"
          class="dismiss-notice-btn"
          aria-label="Dismiss error"
          onclick={() => {
            catalogNotice = '';
            catalogNoticeKind = '';
          }}
        >
          <X size={18} aria-hidden="true" />
        </button>
      </div>
    {:else if catalogNotice}
      <p class="catalog-feedback-ok" role="status">
        <CircleCheck size={16} aria-hidden="true" />
        <span>{singleLineText(catalogNotice)}</span>
      </p>
    {/if}

    <form
      class="source-entry"
      onsubmit={(event) => {
        event.preventDefault();
        void addSingleSource();
      }}
    >
      <input
        id="fshare-single-url"
        class="cui-field modal-input mono"
        aria-label="Fshare folder URL"
        bind:value={singleUrl}
        placeholder={singleUrlPlaceholder}
        disabled={addingSingle}
      />
      <button
        type="button"
        class="upload-txt-btn"
        title="Upload local .txt folder list"
        aria-label="Upload local .txt folder list"
        disabled={importingBulk}
        onclick={() => sourceFileInput?.click()}
      >
        <FileUp size={16} aria-hidden="true" />
        <span>.txt</span>
      </button>
      <Button
        type="submit"
        size="sm"
        variant="primary"
        loading={addingSingle}
        disabled={addingSingle || !singleUrl.trim()}
      >
        Add Folder
      </Button>
      <input
        bind:this={sourceFileInput}
        class="sr-only"
        type="file"
        aria-label="Upload Fshare folder list text file"
        accept=".txt,text/plain"
        onchange={(event) => stageSourceFile(event.currentTarget.files)}
      />
    </form>

    {#if stagedFileName}
      <div class="staged-bar">
        <span class="staged-name mono" title={stagedFileName}>{stagedFileName}</span>
        <div class="staged-actions">
          <Button size="sm" variant="ghost" disabled={importingBulk} onclick={clearBulkInput}>
            Clear
          </Button>
          <Button
            size="sm"
            variant="primary"
            loading={importingBulk}
            disabled={importingBulk}
            onclick={importBulkSources}
          >
            Import .txt
          </Button>
        </div>
      </div>
    {/if}

    <div class="bundled-bar">
      <div class="bundled-copy">
        <strong>Curated Vietnamese &amp; 4K Folder List</strong>
        <span>Load or merge the built-in <code>fshare_folder_list.txt</code> bundle.</span>
      </div>
      <Button
        size="sm"
        variant="secondary"
        loading={loadingBundled}
        disabled={loadingBundled || importingBulk}
        onclick={loadBundledFolderList}
        ><ListChecks size={16} aria-hidden="true" />
        Load Bundled List
      </Button>
    </div>

    <div class="folders-list-section">
      <div class="folders-list-head">
        <label class="list-label" for="fshare-source-filter">
          Configured Folders ({filteredSources.length.toLocaleString()})
        </label>
        <input
          id="fshare-source-filter"
          class="cui-field modal-input filter-input"
          aria-label="Filter configured Fshare sources"
          bind:value={filterQuery}
          oninput={() => {
            visibleCount = INITIAL_VISIBLE_SOURCES;
          }}
          placeholder="Search folder label, code, or URL…"
        />
      </div>

      {#if loadingCatalog && sources.length === 0}
        <p class="empty-sources" role="status">Loading configured folder sources…</p>
      {:else if sources.length === 0}
        <p class="empty-sources">
          No folders configured yet — load the bundled list or add a folder URL above.
        </p>
      {:else if filteredSources.length === 0}
        <p class="empty-sources">No folders match "{filterQuery.trim()}".</p>
      {:else}
        <ul class="source-rows" aria-label="Configured Fshare folder sources">
          {#each visibleSources as source (source.source_id)}
            <li class="source-row">
              <div class="source-meta">
                <div class="source-title-line">
                  <strong class="source-label" title={source.label}>{source.label}</strong>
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
                <Trash2 size={16} aria-hidden="true" />
              </button>
            </li>
          {/each}
        </ul>

        {#if filteredSources.length > visibleCount}
          <Button
            size="sm"
            variant="ghost"
            width="100%"
            onclick={() => {
              visibleCount += VISIBLE_STEP;
            }}
          >
            Show More ({(filteredSources.length - visibleCount).toLocaleString()} remaining)
          </Button>
        {/if}
      {/if}
    </div>
  </div>

  {#snippet footer()}
    <div class="modal-footer-split">
      <Button
        size="sm"
        variant="secondary"
        loading={startingSync}
        disabled={startingSync || syncStatus?.status === 'syncing'}
        onclick={triggerSyncNow}
        ><RefreshCw size={16} aria-hidden="true" />
        {syncStatus?.status === 'syncing' ? 'Syncing…' : 'Sync Catalog Now'}
      </Button>
      <Button
        size="sm"
        variant="primary"
        onclick={() => {
          showFshareModal = false;
        }}
      >
        Done
      </Button>
    </div>
  {/snippet}
</Modal>

<!-- Modal 2: Configure Prowlarr Multi-Indexer Bridge -->
<Modal
  open={showProwlarrModal}
  onClose={() => {
    if (!savingProwlarr) showProwlarrModal = false;
  }}
  maxWidth="520px"
  accent="var(--cui-gold)"
  ariaLabel="Configure Prowlarr bridge"
>
  {#snippet header()}
    <div class="modal-title-wrap">
      <img class="tile-logo" src="/images/integrations/prowlarr.svg" alt="" />
      <div>
        <h3>Configure Prowlarr bridge</h3>
        <p class="modal-subtitle">
          Query your external Prowlarr server across all enabled torrent and Usenet indexers.
        </p>
      </div>
    </div>
    <button
      type="button"
      class="close-btn"
      aria-label="Close Prowlarr configuration dialog"
      disabled={savingProwlarr}
      onclick={() => {
        showProwlarrModal = false;
      }}
    >
      <X size={18} aria-hidden="true" />
    </button>
  {/snippet}

  <form
    class="prowlarr-modal-form ux"
    novalidate
    onsubmit={(event) => {
      event.preventDefault();
      void saveProwlarr();
    }}
  >
    <FormErrorSummary items={prowlarrSummaryItems} />

    {#if prowlarrChangedElsewhere}
      <button type="button" class="reload-config" onclick={() => resetProwlarrForm()}>
        Configuration changed elsewhere · Reload latest values
      </button>
    {/if}

    <div
      class="modal-field u244-fd"
      class:is-bad={Boolean(prowlarrFieldErrors.url)}
      class:is-good={prowlarrTried && !prowlarrFieldErrors.url && prowlarrUrl.trim().length > 0}
      class:is-shake={prowlarrShakingKeys.includes('url')}
    >
      <label for="prowlarr-url">Server URL</label>
      <div class="u244-bx">
        <input
          id="prowlarr-url"
          class="cui-field modal-input mono"
          bind:value={prowlarrUrl}
          placeholder="http://localhost:9696"
          spellcheck="false"
          aria-invalid={Boolean(prowlarrFieldErrors.url)}
          aria-describedby={prowlarrFieldErrors.url ? 'prowlarr-err-url' : undefined}
          oninput={revalidateProwlarr}
        />
        <span class="u244-ok" aria-hidden="true"></span>
      </div>
      <div class="u244-ms">
        <div><span id="prowlarr-err-url">{prowlarrFieldErrors.url ?? ''}</span></div>
      </div>
      <span class="field-hint">Base URL of your Prowlarr instance (including port).</span>
    </div>

    <div
      class="modal-field u244-fd"
      class:is-bad={Boolean(prowlarrFieldErrors.api_key)}
      class:is-good={prowlarrTried &&
        !prowlarrFieldErrors.api_key &&
        prowlarrApiKey.trim().length > 0}
      class:is-shake={prowlarrShakingKeys.includes('api_key')}
    >
      <label for="prowlarr-key">API Key</label>
      <div class="u244-bx">
        <input
          id="prowlarr-key"
          class="cui-field modal-input mono"
          type="password"
          bind:value={prowlarrApiKey}
          placeholder="Prowlarr Settings -> General -> API Key"
          autocomplete="off"
          spellcheck="false"
          aria-invalid={Boolean(prowlarrFieldErrors.api_key)}
          aria-describedby={prowlarrFieldErrors.api_key ? 'prowlarr-err-key' : undefined}
          oninput={revalidateProwlarr}
        />
        <span class="u244-ok" aria-hidden="true"></span>
      </div>
      <div class="u244-ms">
        <div><span id="prowlarr-err-key">{prowlarrFieldErrors.api_key ?? ''}</span></div>
      </div>
      <span class="field-hint">Found in Prowlarr under Settings → General → Security.</span>
    </div>

    {#if prowlarrError}
      <div class="tile-error-bar" role="alert">
        <CircleAlert size={16} aria-hidden="true" />
        <span>{singleLineText(prowlarrError)}</span>
      </div>
    {:else if prowlarrFeedback}
      <p class="catalog-feedback-ok" role="status">
        <CircleCheck size={16} aria-hidden="true" />
        <span>{singleLineText(prowlarrFeedback)}</span>
      </p>
    {/if}
  </form>

  {#snippet footer()}
    <div class="modal-footer-right">
      <Button
        variant="secondary"
        size="sm"
        loading={testingProwlarr}
        disabled={testingProwlarr || savingProwlarr}
        onclick={testProwlarr}
        ><Network size={16} aria-hidden="true" />
        Test
      </Button>
      <Button
        variant="ghost"
        size="sm"
        disabled={savingProwlarr}
        onclick={() => {
          showProwlarrModal = false;
        }}
      >
        Cancel
      </Button>
      <Button
        variant="primary"
        size="sm"
        loading={savingProwlarr}
        disabled={savingProwlarr}
        onclick={() => void saveProwlarr()}
      >
        Save
      </Button>
    </div>
  {/snippet}
</Modal>

<style>
  /* ponytail: five 58px rails reserve content width; stack below 1040px of actual panel space. */
  .sources-expanding-wrap :global(.u389-p.on) {
    min-width: 0;
  }
  .sources-expanding-wrap :global(.u389-banner-head) {
    flex-wrap: wrap;
    gap: 0.5rem 1rem;
  }
  .sources-expanding-wrap :global(.u389-banner-sub) {
    white-space: normal;
  }
  @container (max-width: 1040px) {
    .sources-expanding-wrap :global(.u389.fill-height) {
      flex: none;
      flex-direction: column;
      height: auto;
      min-height: 0;
      padding: 6px;
    }
    .sources-expanding-wrap :global(.u389-p),
    .sources-expanding-wrap :global(.u389-p.on) {
      flex: none;
      min-width: 0;
      height: auto;
      min-height: 0;
    }
    .sources-expanding-wrap :global(.u389-trig) {
      position: relative;
      inset: auto;
      min-height: 52px;
    }
    .sources-expanding-wrap :global(.u389-ic) {
      position: static;
      transform: none;
      width: 30px;
      height: 30px;
      flex: none;
    }
    .sources-expanding-wrap :global(.u389-lb) {
      position: static;
      transform: none;
      font-size: 15px;
      white-space: normal;
    }
    .sources-expanding-wrap :global(.u389-p:not(.on) .u389-ds) {
      display: none;
    }
    .sources-expanding-wrap :global(.u389-content) {
      flex: none;
      min-height: auto;
    }
  }

  .sources-expanding-wrap {
    container-type: inline-size;
    width: 100%;
    flex: 1;
    min-width: 0;
    min-height: 0;
    display: flex;
    flex-direction: column;
    box-sizing: border-box;
  }

  .sources-workspace {
    display: grid;
    grid-template-columns: minmax(0, 1.35fr) minmax(260px, 0.85fr);
    gap: var(--cui-space-md);
    align-items: stretch;
    flex: 1;
    min-width: 0;
    min-height: 0;
  }

  .sub-card {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-md);
    min-width: 0;
    padding: 20px 22px;
    border: 1px solid var(--cui-line);
    border-radius: var(--cui-radius-card, 8px);
    background: var(--cui-surface-2);
    overflow: hidden;
  }

  .stretch-card {
    height: 100%;
    min-height: 0;
  }

  .sub-card-head {
    display: flex;
    align-items: center;
    gap: var(--cui-space-xs);
    padding-bottom: var(--cui-space-xs);
    border-bottom: 1px solid var(--cui-line);
    color: var(--cui-primary);
  }

  .sub-card-head h3 {
    margin: 0;
    color: var(--cui-text-primary);
    font: 700 var(--cui-text-sm)/1.25 var(--cui-font-heading);
    letter-spacing: -0.01em;
  }

  .kv-stack {
    display: flex;
    flex-direction: column;
  }

  .kv-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--cui-space-sm);
    padding: 10px 0;
    font-size: var(--cui-text-sm);
  }

  .kv-row:not(:last-child) {
    border-bottom: 1px solid var(--cui-line);
  }

  .kv-row > span:first-child {
    color: var(--cui-text-secondary);
    font-size: var(--cui-text-xs);
  }

  .kv-value {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    max-width: 280px;
  }

  .overview-copy {
    margin: 0;
    color: var(--cui-text-secondary);
    font-size: var(--cui-text-sm);
    line-height: 1.5;
  }

  .kpi-grid-3 {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: var(--cui-space-xs);
  }

  .kpi-cell {
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding: 12px 14px;
    border: 1px solid var(--cui-line);
    border-radius: var(--cui-radius-card, 8px);
    background: var(--cui-surface-1);
  }

  .kpi-cell small {
    color: var(--cui-text-tertiary);
    font: 600 var(--cui-text-xs)/1.2 var(--cui-font-body);
  }

  .kpi-cell b {
    color: var(--cui-text-primary);
    font: 700 var(--cui-text-lg)/1.2 var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
  }

  .kpi-cell b.kpi-date {
    font-size: var(--cui-text-xs);
    line-height: 1.4;
  }

  .preview-folder-list {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 6px;
    overflow: auto;
    overscroll-behavior: contain;
    scrollbar-gutter: stable;
    min-height: 0;
  }

  .preview-folder-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding: 8px 10px;
    border: 1px solid var(--cui-line);
    clip-path: var(--cui-chamfer-xs);
    background: color-mix(in srgb, var(--cui-surface-1) 84%, transparent);
    font-size: var(--cui-text-xs);
  }

  .preview-folder-row strong {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--cui-text-primary);
  }

  .sr-only {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
    white-space: nowrap;
  }

  .u244-bx {
    position: relative;
  }

  .u244-bx input {
    width: 100%;
    padding-inline-end: 36px;
  }

  .u244-fd.is-bad input {
    border-color: var(--ux-danger);
    box-shadow: inset 0 0 0 1px var(--ux-danger);
  }

  .u244-fd.is-good input {
    border-color: color-mix(in srgb, var(--ux-mint) 60%, transparent);
  }

  .u244-fd.is-shake .u244-bx {
    animation: u244-sh 0.4s;
  }

  @keyframes u244-sh {
    20%,
    60% {
      transform: translateX(-5px);
    }
    40%,
    80% {
      transform: translateX(5px);
    }
  }

  .u244-ok {
    position: absolute;
    right: 10px;
    top: 50%;
    margin-top: -9px;
    width: 18px;
    height: 18px;
    border-radius: 50%;
    background: var(--ux-mint);
    transform: scale(0);
    pointer-events: none;
    transition: transform 0.35s cubic-bezier(0.3, 1.7, 0.5, 1);
  }

  .u244-ok::after {
    content: '';
    position: absolute;
    left: 6px;
    top: 3px;
    width: 4px;
    height: 8px;
    border: solid var(--ux-accent-ink);
    border-width: 0 2px 2px 0;
    transform: rotate(45deg);
  }

  .u244-fd.is-good .u244-ok {
    transform: none;
  }

  .u244-ms {
    display: grid;
    grid-template-rows: 0fr;
    transition: grid-template-rows 0.3s cubic-bezier(0.3, 1, 0.4, 1);
  }

  .u244-ms > div {
    min-height: 0;
    overflow: hidden;
    font-size: var(--cui-text-xs);
    font-weight: 600;
    color: var(--ux-danger);
  }

  .u244-fd.is-bad .u244-ms {
    grid-template-rows: 1fr;
  }

  @media (prefers-reduced-motion: reduce) {
    .u244-ms,
    .u244-ok {
      transition: none;
    }
    .u244-fd.is-shake .u244-bx {
      animation: none;
    }
  }

  .sub-card-head-end {
    margin-inline-start: auto;
    display: inline-flex;
    align-items: center;
  }

  .sources-main {
    display: flex;
    flex-direction: column;
    flex: 1 1 0;
    height: 100%;
    min-width: 0;
    min-height: 0;
    overflow: hidden;
  }

  .panel-app-logo {
    width: 24px;
    height: 24px;
    object-fit: contain;
    display: block;
  }

  .bento-body {
    gap: 0.75rem;
    display: flex;
    flex: 1;
    min-height: 0;
    flex-direction: column;
    padding: 0;
  }

  .tile-top-right {
    display: flex;
    align-items: center;
    gap: 0.35rem;
    flex-shrink: 0;
  }

  .icon-refresh-btn {
    display: grid;
    place-items: center;
    width: 28px;
    height: 28px;
    padding: 0;
    border: 1px solid var(--cui-line);
    border-radius: var(--cui-radius-sm);
    background: var(--cui-surface-1);
    color: var(--cui-text-secondary);
    cursor: pointer;
  }

  .icon-refresh-btn:hover:not(:disabled) {
    color: var(--cui-primary);
    border-color: var(--cui-primary);
  }

  .icon-refresh-btn:focus-visible,
  .upload-txt-btn:focus-visible,
  .delete-source-btn:focus-visible,
  .dismiss-notice-btn:focus-visible,
  .reload-config:focus-visible {
    outline: var(--cui-focus-ring);
    outline-offset: var(--cui-focus-offset);
  }

  .spinning {
    animation: spin 1s linear infinite;
  }

  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }

  .pill-strip {
    display: flex;
    flex-wrap: wrap;
    gap: 0.4rem;
  }

  .metric-pill {
    display: inline-flex;
    align-items: center;
    gap: 0.35rem;
    max-width: 100%;
    padding: 3px 9px;
    border-radius: var(--cui-radius-full);
    border: 1px solid var(--cui-line);
    background: var(--cui-surface-1);
    font: 600 var(--cui-text-xs)/1.3 var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    color: var(--cui-text-primary);
  }

  .metric-pill .pill-key {
    color: var(--cui-text-tertiary);
  }

  .metric-pill strong {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    max-width: 220px;
  }

  .tile-error-bar {
    display: flex;
    align-items: center;
    gap: 0.4rem;
    padding: 0.4rem 0.65rem;
    border-radius: var(--cui-radius-sm);
    border: 1px solid color-mix(in srgb, var(--cui-danger) 40%, var(--cui-line));
    background: color-mix(in srgb, var(--cui-danger) 10%, var(--cui-surface-1));
    color: var(--cui-danger);
    font-size: var(--cui-text-xs);
  }

  .tile-error-bar :global(svg) {
    flex-shrink: 0;
  }

  .tile-error-bar span:nth-child(2) {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .tile-footer {
    margin-top: auto;
    display: flex;
    align-items: center;
    justify-content: flex-end;
    flex-wrap: wrap;
    gap: 0.45rem;
    padding-top: 0.75rem;
    border-top: 1px solid var(--cui-line);
  }

  @media (max-width: 1080px) {
    .sources-workspace {
      grid-template-columns: 1fr;
    }
  }

  @media (max-width: 900px) {
    .sources-expanding-wrap {
      flex: none;
      padding-bottom: var(--cui-space-md);
    }
  }

  @media (max-width: 560px) {
    .kpi-grid-3 {
      grid-template-columns: 1fr;
    }
  }

  /* ── Modals ── */
  .modal-title-wrap {
    display: flex;
    align-items: flex-start;
    gap: 0.65rem;
    min-width: 0;
  }

  .modal-title-wrap h3 {
    margin: 0;
    font-family: var(--cui-font-heading);
    font-size: var(--cui-text-lg);
    font-weight: 700;
    color: var(--cui-text-primary);
  }

  .modal-subtitle {
    margin: 3px 0 0;
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
    line-height: 1.4;
  }

  .fshare-modal-body {
    display: flex;
    flex-direction: column;
    gap: 0.85rem;
  }

  .catalog-feedback-ok {
    margin: 0;
    display: flex;
    align-items: center;
    gap: 0.4rem;
    padding: 0.45rem 0.65rem;
    border-radius: var(--cui-radius-sm);
    border: 1px solid color-mix(in srgb, var(--cui-secondary) 36%, var(--cui-line));
    background: color-mix(in srgb, var(--cui-secondary) 9%, var(--cui-surface-1));
    color: var(--cui-secondary);
    font-size: var(--cui-text-xs);
  }

  .dismiss-notice-btn {
    display: grid;
    place-items: center;
    border: 0;
    background: transparent;
    color: inherit;
    cursor: pointer;
    padding: 2px;
  }

  .source-entry {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.45rem;
  }

  .modal-input.mono {
    font-family: var(--cui-font-mono);
  }

  .source-entry .modal-input {
    flex: 1 1 240px;
    min-width: 0;
  }

  .upload-txt-btn {
    display: inline-flex;
    align-items: center;
    gap: 0.25rem;
    height: 38px;
    padding: 0 0.65rem;
    border: 1px solid var(--cui-line);
    border-radius: var(--cui-radius-control);
    background: var(--cui-surface-2);
    color: var(--cui-text-secondary);
    font: 700 var(--cui-text-xs)/1 var(--cui-font-mono);
    cursor: pointer;
  }

  .upload-txt-btn:hover:not(:disabled) {
    color: var(--cui-primary);
    border-color: var(--cui-primary);
  }

  .staged-bar,
  .bundled-bar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 0.5rem;
    padding: 0.6rem 0.75rem;
    border-radius: var(--cui-radius-control);
    border: 1px solid var(--cui-line);
    background: var(--cui-surface-1);
  }

  .staged-name {
    font: 600 var(--cui-text-xs)/1.3 var(--cui-font-mono);
    color: var(--cui-primary);
  }

  .staged-actions {
    display: flex;
    align-items: center;
    gap: 0.4rem;
  }

  .bundled-copy {
    display: flex;
    flex-direction: column;
    gap: 2px;
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
  }

  .bundled-copy strong {
    color: var(--cui-text-primary);
    font-size: var(--cui-text-sm);
  }

  .folders-list-section {
    display: flex;
    flex-direction: column;
    gap: 0.55rem;
    padding-top: 0.4rem;
    border-top: 1px solid var(--cui-line);
  }

  .folders-list-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 0.5rem;
  }

  .list-label {
    font: 700 var(--cui-text-xs)/1.2 var(--cui-font-mono);
    color: var(--cui-text-secondary);
  }

  .filter-input {
    flex: 1 1 220px;
    max-width: 300px;
  }

  .source-rows {
    list-style: none;
    margin: 0;
    padding: 0;
    max-height: 260px;
    overflow-y: auto;
    overscroll-behavior: contain;
    scrollbar-gutter: stable;
    display: flex;
    flex-direction: column;
    gap: 0.35rem;
  }

  .source-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 0.5rem;
    padding: 0.45rem 0.65rem;
    border-radius: var(--cui-radius-sm);
    border: 1px solid var(--cui-line);
    background: var(--cui-surface-2);
  }

  .source-meta {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
    flex: 1;
  }

  .source-title-line {
    display: flex;
    align-items: center;
    gap: 0.45rem;
    min-width: 0;
  }

  .source-label {
    font-size: var(--cui-text-sm);
    color: var(--cui-text-primary);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .source-code {
    padding: 1px 6px;
    border-radius: var(--cui-radius-sm, 4px);
    background: var(--cui-surface-0);
    color: var(--cui-text-tertiary);
    font: 600 var(--cui-text-xs)/1.3 var(--cui-font-mono);
    flex-shrink: 0;
  }

  .source-url {
    font: 400 var(--cui-text-xs)/1.3 var(--cui-font-mono);
    color: var(--cui-primary);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    text-decoration: none;
  }

  .source-url:hover {
    text-decoration: underline;
  }

  .delete-source-btn {
    display: grid;
    place-items: center;
    width: 30px;
    height: 30px;
    border: 1px solid transparent;
    border-radius: var(--cui-radius-sm);
    background: transparent;
    color: var(--cui-text-tertiary);
    cursor: pointer;
    flex-shrink: 0;
  }

  .delete-source-btn:hover:not(:disabled) {
    color: var(--cui-danger);
    border-color: color-mix(in srgb, var(--cui-danger) 40%, var(--cui-line));
  }

  .empty-sources {
    margin: 0;
    padding: 1rem;
    text-align: center;
    font-size: var(--cui-text-sm);
    color: var(--cui-text-secondary);
  }

  .prowlarr-modal-form {
    display: flex;
    flex-direction: column;
    gap: 0.85rem;
  }

  .modal-field {
    display: flex;
    flex-direction: column;
    gap: 0.3rem;
  }

  .modal-field label {
    font: 700 var(--cui-text-xs)/1.2 var(--cui-font-mono);
    color: var(--cui-text-secondary);
  }

  .field-hint {
    font-size: var(--cui-text-xs);
    color: var(--cui-text-tertiary);
  }

  .reload-config {
    padding: 0.45rem 0.65rem;
    border-radius: var(--cui-radius-sm);
    border: 1px solid color-mix(in srgb, var(--cui-gold) 45%, var(--cui-line));
    background: color-mix(in srgb, var(--cui-gold) 12%, var(--cui-surface-1));
    color: var(--cui-gold);
    font: 700 var(--cui-text-xs)/1.3 var(--cui-font-mono);
    cursor: pointer;
    text-align: left;
  }

  .modal-footer-split {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: var(--cui-space-xs);
    width: 100%;
  }

  .modal-footer-right {
    display: flex;
    align-items: center;
    justify-content: flex-end;
    flex-wrap: wrap;
    gap: var(--cui-space-xs);
    width: 100%;
  }

  @media (prefers-reduced-motion: reduce) {
    .spinning {
      animation: none;
    }
  }
</style>
