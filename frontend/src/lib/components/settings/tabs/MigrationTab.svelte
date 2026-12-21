<!-- Lucian UX/UI Prompt #015 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#015 -->
<!-- Lucian UX/UI Prompt #433 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#433 -->
<script lang="ts" module>
  import { serviceUrl } from '../pluginForm';
  import { post } from '$lib/api/client';
  import { ApiError } from '$lib/api/errors';
  import type { ArrMigrateExecuteRequest } from '$lib/api/generated/ArrMigrateExecuteRequest';
  import type { ArrMigrateExecuteResponse } from '$lib/api/generated/ArrMigrateExecuteResponse';
  import type { ArrMigrateKind } from '$lib/api/generated/ArrMigrateKind';
  import type { ArrMigratePreviewRequest } from '$lib/api/generated/ArrMigratePreviewRequest';
  import type { ArrMigratePreviewResponse } from '$lib/api/generated/ArrMigratePreviewResponse';
  import type { LibraryDiskScanRequest } from '$lib/api/generated/LibraryDiskScanRequest';
  import type { LibraryDiskScanResponse } from '$lib/api/generated/LibraryDiskScanResponse';
  import type { PathMappingDto } from '$lib/api/generated/PathMappingDto';

  export type DiskScanScope = 'all' | 'movie' | 'series';

  export interface PathMappingRow {
    id: number;
    from: string;
    to: string;
  }

  export interface ArrMigrationFormInput {
    kind: ArrMigrateKind;
    url: string;
    apiKey: string;
    monitoredOnly: boolean;
    pathMappings: ReadonlyArray<{ from: string; to: string }>;
  }

  export interface DiskScanFormInput {
    scope: DiskScanScope;
    pathOverride: string;
  }

  export type PayloadBuildResult<T> = { ok: true; payload: T } | { ok: false; error: string };

  export const ARR_KIND_OPTIONS: ReadonlyArray<{
    value: ArrMigrateKind;
    label: string;
    icon: string;
    defaultPort: number;
    exampleFrom: string;
    exampleTo: string;
  }> = [
    {
      value: 'radarr',
      label: 'Radarr (Movies)',
      icon: 'movie',
      defaultPort: 7878,
      exampleFrom: '/movies',
      exampleTo: '/data/movies',
    },
    {
      value: 'sonarr',
      label: 'Sonarr (TV Series)',
      icon: 'live_tv',
      defaultPort: 8989,
      exampleFrom: '/tv',
      exampleTo: '/data/tv',
    },
  ];

  export const DISK_SCAN_SCOPE_OPTIONS: ReadonlyArray<{
    value: DiskScanScope;
    label: string;
    icon: string;
    summary: string;
  }> = [
    {
      value: 'all',
      label: 'All Root Folders',
      icon: 'folder_copy',
      summary: 'Scan configured movie and series root directories.',
    },
    {
      value: 'movie',
      label: 'Movies Only',
      icon: 'movie',
      summary: 'Adopt standalone movie files and .vi/.en sidecars.',
    },
    {
      value: 'series',
      label: 'Series Only',
      icon: 'live_tv',
      summary: 'Adopt show trees, season episodes, and sidecars.',
    },
  ];

  function kindDisplayName(kind: ArrMigrateKind): string {
    return kind === 'radarr' ? 'Radarr' : 'Sonarr';
  }

  export function validateArrConnection(
    kind: ArrMigrateKind,
    rawUrl: string,
    rawApiKey: string,
  ): { ok: true; url: string; apiKey: string } | { ok: false; error: string } {
    const label = kindDisplayName(kind);
    const trimmedUrl = rawUrl.trim().replace(/\/+$/, '');
    if (!trimmedUrl) {
      return {
        ok: false,
        error: `Enter the ${label} base URL (for example http://192.168.1.10:${kind === 'radarr' ? 7878 : 8989}).`,
      };
    }

    const url = serviceUrl(trimmedUrl, kind === 'radarr' ? 7878 : 8989);
    if (!url)
      return {
        ok: false,
        error: `${label}: enter a host, IP:port or http:// or https:// URL without credentials or query parameters.`,
      };

    const trimmedKey = rawApiKey.trim();
    if (!trimmedKey) {
      return {
        ok: false,
        error: `Enter the ${label} API key from ${label} Settings -> General -> Security.`,
      };
    }

    return { ok: true, url, apiKey: trimmedKey };
  }

  export function serializePathMappings(
    rows: ReadonlyArray<{ from: string; to: string }>,
  ): PayloadBuildResult<PathMappingDto[]> {
    const mappings: PathMappingDto[] = [];

    for (let index = 0; index < rows.length; index += 1) {
      const from = rows[index].from.trim();
      const to = rows[index].to.trim();

      if (!from && !to) continue;

      if (!from || !to) {
        return {
          ok: false,
          error: `Path mapping row ${index + 1} requires both remote container path and local Flasharr path.`,
        };
      }

      if (!from.startsWith('/') || !to.startsWith('/')) {
        return {
          ok: false,
          error: `Path mapping row ${index + 1} must use absolute paths starting with "/".`,
        };
      }

      if (from.split('/').includes('..') || to.split('/').includes('..')) {
        return {
          ok: false,
          error: `Path mapping row ${index + 1} must not contain ".." traversal segments.`,
        };
      }

      mappings.push({ from, to });
    }

    return { ok: true, payload: mappings };
  }

  export function buildArrPreviewPayload(
    input: Pick<ArrMigrationFormInput, 'kind' | 'url' | 'apiKey'>,
  ): PayloadBuildResult<ArrMigratePreviewRequest> {
    const conn = validateArrConnection(input.kind, input.url, input.apiKey);
    if (!conn.ok) return conn;

    return {
      ok: true,
      payload: {
        kind: input.kind,
        url: conn.url,
        api_key: conn.apiKey,
      },
    };
  }

  export function buildArrExecutePayload(
    input: ArrMigrationFormInput,
  ): PayloadBuildResult<ArrMigrateExecuteRequest> {
    const conn = validateArrConnection(input.kind, input.url, input.apiKey);
    if (!conn.ok) return conn;

    const mappings = serializePathMappings(input.pathMappings);
    if (!mappings.ok) return mappings;

    return {
      ok: true,
      payload: {
        kind: input.kind,
        url: conn.url,
        api_key: conn.apiKey,
        path_mappings: mappings.payload,
        monitored_only: input.monitoredOnly,
      },
    };
  }

  export function buildDiskScanPayload(
    input: DiskScanFormInput,
  ): PayloadBuildResult<LibraryDiskScanRequest> {
    const trimmedPath = input.pathOverride.trim();

    if (!trimmedPath) {
      return {
        ok: true,
        payload: {
          kind: input.scope,
        },
      };
    }

    if (!trimmedPath.startsWith('/')) {
      return {
        ok: false,
        error: 'Custom scan folder path must be an absolute path starting with "/".',
      };
    }

    if (trimmedPath.split('/').includes('..')) {
      return {
        ok: false,
        error: 'Custom scan folder path must not contain ".." traversal segments.',
      };
    }

    return {
      ok: true,
      payload: {
        kind: input.scope,
        path: trimmedPath,
      },
    };
  }

  export async function previewArrMigration(
    payload: ArrMigratePreviewRequest,
  ): Promise<ArrMigratePreviewResponse> {
    return post<ArrMigratePreviewResponse>('/api/library/migrate/arr/preview', payload);
  }

  export async function executeArrMigration(
    payload: ArrMigrateExecuteRequest,
  ): Promise<ArrMigrateExecuteResponse> {
    return post<ArrMigrateExecuteResponse>('/api/library/migrate/arr', payload);
  }

  export async function runLibraryDiskScan(
    payload: LibraryDiskScanRequest,
  ): Promise<LibraryDiskScanResponse> {
    return post<LibraryDiskScanResponse>('/api/library/scan', payload);
  }

  export function formatMigrationApiError(error: unknown, contextLabel: string): string {
    if (error instanceof ApiError) {
      const fieldSuffix =
        error.fields.length > 0
          ? ` (${error.fields.map((f) => `${f.field}: ${f.message}`).join('; ')})`
          : '';

      if (error.code === 'network_error' || error.status === 0) {
        return `Network error during ${contextLabel}: Flasharr server could not be reached. Check the server connection and try again.`;
      }

      if (
        error.code === 'auth_failed' ||
        error.code === 'forbidden' ||
        error.status === 401 ||
        error.status === 403
      ) {
        return `Authentication rejected during ${contextLabel}: ${error.message}${fieldSuffix}`;
      }

      return `${error.message}${fieldSuffix}`;
    }

    if (error instanceof Error && error.message) {
      return error.message;
    }

    return `${contextLabel} failed unexpectedly. Verify your inputs and try again.`;
  }
</script>

<script lang="ts">
  import { tick } from 'svelte';
  import { pluginsStore } from '$lib/stores/plugins.svelte';
  import PluginInstanceForm from '../PluginInstanceForm.svelte';
  import { Badge, Button } from '@media-set/core-ui';
  import MigrationSourceKindRadio from '$lib/components/settings/MigrationSourceKindRadio.svelte';
  import { toasts } from '$lib/stores/toasts';

  // ── Card 1: 1-Click Legacy Sonarr / Radarr Migration State ──
  let arrKind = $state<ArrMigrateKind>('radarr');
  let arrUrl = $state('');
  let arrApiKey = $state('');
  let revealApiKey = $state(false);
  let monitoredOnly = $state(false);
  let nextRowId = $state(2);
  let pathMappings = $state<PathMappingRow[]>([{ id: 1, from: '', to: '' }]);

  let previewing = $state(false);
  let executing = $state(false);
  let arrError = $state('');
  let previewResult = $state<ArrMigratePreviewResponse | null>(null);
  let executeResult = $state<ArrMigrateExecuteResponse | null>(null);

  const activeKindMeta = $derived(
    ARR_KIND_OPTIONS.find((item) => item.value === arrKind) ?? ARR_KIND_OPTIONS[0],
  );

  const urlPlaceholder = $derived(`http://192.168.1.10:${activeKindMeta.defaultPort}`);

  // ── Card 2: Existing-Disk Media Folder Adoption State ──
  let scanScope = $state<DiskScanScope>('all');
  let scanPathOverride = $state('');
  let scanningDisk = $state(false);
  let scanError = $state('');
  let scanResult = $state<LibraryDiskScanResponse | null>(null);
  let unmatchedExpanded = $state(false);

  let heading = $state<HTMLHeadingElement>();
  let mediaPlugin = $state<string>('');
  let loadingMedia = $state(false);
  const step = $derived(
    executeResult
      ? '3 of 3: Import complete'
      : previewResult
        ? '2 of 3: Review import'
        : '1 of 3: Connect to Arr Suite',
  );

  async function openMedia(slug: string) {
    loadingMedia = true;
    arrError = '';
    try {
      await pluginsStore.load();
      if (!pluginsStore.pluginOf(slug)) throw new Error();
      mediaPlugin = slug;
    } catch {
      arrError = 'Could not load the media server settings. Retry or open Settings > Integrations.';
    } finally {
      loadingMedia = false;
    }
  }

  function resetSource(next: ArrMigrateKind) {
    arrUrl = '';
    arrApiKey = '';
    revealApiKey = false;
    monitoredOnly = false;
    mediaPlugin = '';
    pathMappings = [{ id: nextRowId++, from: '', to: '' }];
    arrKind = next;
    arrError = '';
    previewResult = null;
    executeResult = null;
  }

  function selectArrKind(next: ArrMigrateKind): void {
    if (arrKind !== next) resetSource(next);
  }

  function addPathMappingRow(prefillFrom = ''): void {
    const trimmedPrefill = prefillFrom.trim();
    if (trimmedPrefill) {
      const emptyRow = pathMappings.find((row) => !row.from.trim() && !row.to.trim());
      if (emptyRow) {
        emptyRow.from = trimmedPrefill;
        return;
      }
      if (pathMappings.some((row) => row.from.trim() === trimmedPrefill)) {
        return;
      }
    }
    pathMappings = [...pathMappings, { id: nextRowId, from: trimmedPrefill, to: '' }];
    nextRowId += 1;
  }

  function removePathMappingRow(id: number): void {
    const remaining = pathMappings.filter((row) => row.id !== id);
    if (remaining.length === 0) {
      pathMappings = [{ id: nextRowId, from: '', to: '' }];
      nextRowId += 1;
      return;
    }
    pathMappings = remaining;
  }

  async function handlePreviewMigration(): Promise<void> {
    arrError = '';
    executeResult = null;

    const built = buildArrPreviewPayload({
      kind: arrKind,
      url: arrUrl,
      apiKey: arrApiKey,
    });

    if (!built.ok) {
      arrError = built.error;
      toasts.error(built.error);
      return;
    }

    previewing = true;
    try {
      const summary = await previewArrMigration(built.payload);
      previewResult = summary;
      arrUrl = built.payload.url;
      revealApiKey = false;
      await tick();
      heading?.focus();
      toasts.success(
        `Verified ${summary.app_name} v${summary.version} (${summary.titles_count} titles found).`,
      );
    } catch (error) {
      previewResult = null;
      const message = formatMigrationApiError(error, `${activeKindMeta.label} preview`);
      arrError = message;
      toasts.error(message);
    } finally {
      previewing = false;
    }
  }

  async function handleExecuteMigration(): Promise<void> {
    if (!previewResult || executing || executeResult) return;
    arrError = '';

    const built = buildArrExecutePayload({
      kind: arrKind,
      url: arrUrl,
      apiKey: arrApiKey,
      monitoredOnly,
      pathMappings,
    });

    if (!built.ok) {
      arrError = built.error;
      toasts.error(built.error);
      return;
    }

    executing = true;
    try {
      const result = await executeArrMigration(built.payload);
      executeResult = result;
      arrApiKey = '';
      await tick();
      heading?.focus();
      const importedTitles = result.movies_imported + result.series_imported;
      toasts.success(
        `Imported ${importedTitles} titles, ${result.files_linked} files, and queued ${result.wanted_queued} wanted items.`,
      );
    } catch (error) {
      const message = formatMigrationApiError(error, `${activeKindMeta.label} import`);
      arrError = message;
      toasts.error(message);
    } finally {
      executing = false;
    }
  }

  async function handleDiskScan(): Promise<void> {
    scanError = '';

    const built = buildDiskScanPayload({
      scope: scanScope,
      pathOverride: scanPathOverride,
    });

    if (!built.ok) {
      scanError = built.error;
      toasts.error(built.error);
      return;
    }

    scanningDisk = true;
    try {
      const result = await runLibraryDiskScan(built.payload);
      scanResult = result;
      unmatchedExpanded = result.unmatched_files.length > 0 && result.unmatched_files.length <= 5;
      toasts.success(
        `Scan complete: ${result.files_adopted} media files adopted and ${result.subtitles_linked} sidecar subtitles linked.`,
      );
    } catch (error) {
      const message = formatMigrationApiError(error, 'disk library scan');
      scanError = message;
      toasts.error(message);
    } finally {
      scanningDisk = false;
    }
  }
  type MigrationFocus = 'arr' | 'disk';
  let workflowFocus = $state<MigrationFocus>('arr');

  function handleScanScopeKeydown(event: KeyboardEvent): void {
    if (!['ArrowLeft', 'ArrowRight', 'ArrowUp', 'ArrowDown', 'Home', 'End'].includes(event.key)) {
      return;
    }
    event.preventDefault();
    const curIdx = DISK_SCAN_SCOPE_OPTIONS.findIndex((o) => o.value === scanScope);
    const safeIdx = curIdx >= 0 ? curIdx : 0;
    const nextIdx =
      event.key === 'Home'
        ? 0
        : event.key === 'End'
          ? DISK_SCAN_SCOPE_OPTIONS.length - 1
          : event.key === 'ArrowLeft' || event.key === 'ArrowUp'
            ? (safeIdx - 1 + DISK_SCAN_SCOPE_OPTIONS.length) % DISK_SCAN_SCOPE_OPTIONS.length
            : (safeIdx + 1) % DISK_SCAN_SCOPE_OPTIONS.length;
    const nextScope = DISK_SCAN_SCOPE_OPTIONS[nextIdx]!.value;
    scanScope = nextScope;
    scanError = '';
    queueMicrotask(() => {
      document.getElementById(`disk-scan-scope-radio-${nextScope}`)?.focus();
    });
  }
</script>

<div class="migration-workspace">
  <div class="migration-focus-bar" role="group" aria-label="Filter migration workflow view">
    <button
      type="button"
      class="focus-pill"
      disabled={executing || previewing || scanningDisk || loadingMedia}
      class:active={workflowFocus === 'arr'}
      aria-pressed={workflowFocus === 'arr'}
      onclick={() => (workflowFocus = 'arr')}
    >
      Connection Wizard
    </button>
    <button
      type="button"
      class="focus-pill"
      disabled={executing || previewing || scanningDisk || loadingMedia}
      class:active={workflowFocus === 'disk'}
      aria-pressed={workflowFocus === 'disk'}
      onclick={() => (workflowFocus = 'disk')}
    >
      Scan existing folders
    </button>
  </div>

  <div class="migration-grid">
    <!-- Card 1: 1-Click Import from Legacy Sonarr / Radarr -->
    {#if workflowFocus === 'arr'}
      <article class="bento-card migration-card" aria-labelledby="arr-migration-heading">
        <div class="bento-head cyan-accent">
          <span class="material-icons" aria-hidden="true">sync_alt</span>
          <h2 id="arr-migration-heading" tabindex="-1" bind:this={heading}>{step}</h2>
        </div>

        <div class="card-hero">
          <div class="hero-halftone" aria-hidden="true"></div>
          <p class="hero-copy">
            {#if executeResult}
              {activeKindMeta.label} imported. Add another source or connect a media server for library
              updates.
            {:else if previewResult}
              Connected to {arrUrl}. Check folder paths before importing. Missing monitored titles
              may be queued for download.
            {:else}
              Import movies from Radarr or series from Sonarr. Checking the connection reads your
              catalog without changing it. Bare addresses use HTTP. Use HTTPS outside a trusted
              network.
            {/if}
          </p>
        </div>

        <div class="card-body">
          {#if !previewResult}
            <!-- Source Kind Selector (Lucian #015 spring-sliding radio cards) -->
            <div class="field-group">
              <span class="field-label" id="arr-kind-label">
                <span class="material-icons" aria-hidden="true">dns</span>SOURCE APPLICATION
              </span>
              <MigrationSourceKindRadio
                options={ARR_KIND_OPTIONS}
                value={arrKind}
                disabled={previewing || executing}
                labelId="arr-kind-label"
                onSelect={selectArrKind}
              />
            </div>

            <!-- Connection Inputs -->
            <div class="two-col-fields">
              <label class="field-group" for="arr-migrate-url">
                <span class="field-label">
                  <span class="material-icons" aria-hidden="true">lan</span>Server address
                </span>
                <input
                  id="arr-migrate-url"
                  class="mono-input"
                  type="text"
                  inputmode="url"
                  bind:value={arrUrl}
                  placeholder={urlPlaceholder}
                  autocomplete="off"
                  spellcheck="false"
                  disabled={previewing || executing}
                  aria-invalid={!!arrError}
                />
              </label>

              <div class="field-group">
                <label class="field-label" for="arr-migrate-apikey">
                  <span class="material-icons" aria-hidden="true">vpn_key</span>API KEY
                </label>
                <div class="secret-input-wrap">
                  <input
                    id="arr-migrate-apikey"
                    class="mono-input secret-input"
                    type={revealApiKey ? 'text' : 'password'}
                    bind:value={arrApiKey}
                    placeholder="32-character API key"
                    autocomplete="off"
                    spellcheck="false"
                    disabled={previewing || executing}
                    aria-invalid={!!arrError}
                  />
                  <button
                    type="button"
                    class="icon-btn"
                    aria-label={revealApiKey ? 'Hide API key' : 'Show API key'}
                    title={revealApiKey ? 'Hide API key' : 'Show API key'}
                    disabled={previewing || executing}
                    onclick={() => {
                      revealApiKey = !revealApiKey;
                    }}
                  >
                    <span class="material-icons" aria-hidden="true">
                      {revealApiKey ? 'visibility_off' : 'visibility'}
                    </span>
                  </button>
                </div>
              </div>
            </div>
          {:else if !executeResult}
            <!-- Monitored Only Toggle (Lucian #433 animated stroke-draw checkbox) -->
            <label class="toggle-row u433-row" for="arr-monitored-only">
              <input
                id="arr-monitored-only"
                class="u433-in"
                type="checkbox"
                bind:checked={monitoredOnly}
                disabled={previewing || executing}
              />
              <span class="u433-cb" aria-hidden="true">
                <svg viewBox="0 0 24 24"><path d="m5.5 12.5 4 4 9-9.5" /></svg>
              </span>
              <span class="toggle-copy">
                <span class="toggle-title">Import monitored titles only</span>
                <span class="toggle-hint">
                  Skip unmonitored movies or series from the remote {activeKindMeta.label} catalog.
                </span>
              </span>
            </label>

            <!-- Container Path Mappings Editor (Collapsed until needed) -->
            <details
              class="mappings-box mappings-disclosure"
              open={pathMappings.some((r) => r.from.trim() !== '' || r.to.trim() !== '')}
            >
              <summary class="mappings-summary">
                <span class="field-label">
                  <span class="material-icons" aria-hidden="true">alt_route</span>CONTAINER PATH
                  MAPPINGS
                </span>
                <small>Optional remote → local mount prefix rewrites</small>
              </summary>
              <div class="mappings-inner">
                <div class="mappings-header">
                  <div class="mappings-heading-copy">
                    <p class="field-hint">
                      Optional prefix rewrites when the remote server mounts media at a different
                      path than Flasharr (for example <code>{activeKindMeta.exampleFrom}</code> to
                      <code>{activeKindMeta.exampleTo}</code>).
                    </p>
                  </div>
                  <div class="mappings-add-wrap">
                    <Button
                      variant="ghost"
                      size="sm"
                      icon="add"
                      disabled={previewing || executing}
                      onclick={() => addPathMappingRow()}
                    >
                      Add Row
                    </Button>
                  </div>
                </div>

                <div class="mapping-rows">
                  {#each pathMappings as row, index (row.id)}
                    <div class="mapping-row">
                      <label class="sr-only" for={`map-from-${row.id}`}>
                        Remote path {index + 1}
                      </label>
                      <input
                        id={`map-from-${row.id}`}
                        class="mono-input"
                        type="text"
                        bind:value={row.from}
                        placeholder={`Remote (${activeKindMeta.exampleFrom})`}
                        spellcheck="false"
                        disabled={previewing || executing}
                      />
                      <span class="mapping-arrow material-icons" aria-hidden="true">east</span>
                      <label class="sr-only" for={`map-to-${row.id}`}>
                        Local Flasharr path {index + 1}
                      </label>
                      <input
                        id={`map-to-${row.id}`}
                        class="mono-input"
                        type="text"
                        bind:value={row.to}
                        placeholder={`Local (${activeKindMeta.exampleTo})`}
                        spellcheck="false"
                        disabled={previewing || executing}
                      />
                      <button
                        type="button"
                        class="icon-btn remove-row-btn"
                        aria-label={`Remove path mapping row ${index + 1}`}
                        title="Remove path mapping row"
                        disabled={previewing || executing}
                        onclick={() => removePathMappingRow(row.id)}
                      >
                        <span class="material-icons" aria-hidden="true">close</span>
                      </button>
                    </div>
                  {/each}
                </div>
              </div>
            </details>
          {/if}
          <!-- Inline Error Alert -->
          {#if arrError}
            <div class="status-banner error-banner" role="alert">
              <span class="material-icons" aria-hidden="true">error_outline</span>
              <p>{arrError}</p>
            </div>
          {/if}

          <!-- Step 1 Preview Telemetry -->
          {#if previewResult && !executeResult}
            <section class="telemetry-panel" aria-label="Migration preview summary">
              <div class="telemetry-header">
                <div class="verified-server">
                  <Badge variant="primary" noDot={false}>VERIFIED</Badge>
                  <strong class="server-name">{previewResult.app_name}</strong>
                  <span class="server-version">v{previewResult.version}</span>
                </div>
                <span class="step-tag">DRY-RUN SNAPSHOT</span>
              </div>

              <div class="metrics-grid">
                <div class="metric-cell">
                  <small>TITLES</small>
                  <b>{previewResult.titles_count}</b>
                </div>
                <div class="metric-cell">
                  <small>MONITORED</small>
                  <b>{previewResult.monitored_count}</b>
                </div>
                <div class="metric-cell">
                  <small>EPISODES</small>
                  <b>{previewResult.episodes_count}</b>
                </div>
                <div class="metric-cell">
                  <small>ON-DISK FILES</small>
                  <b>{previewResult.files_count}</b>
                </div>
                <div class="metric-cell">
                  <small>PROFILES</small>
                  <b>{previewResult.quality_profiles}</b>
                </div>
                <div class="metric-cell">
                  <small>TAGS</small>
                  <b>{previewResult.tags}</b>
                </div>
              </div>

              <div class="roots-list">
                <span class="roots-caption">
                  REMOTE ROOT FOLDERS ({previewResult.root_folders.length})
                </span>
                {#if previewResult.root_folders.length === 0}
                  <p class="field-hint">No root folders configured on remote server.</p>
                {:else}
                  <div class="root-chips">
                    {#each previewResult.root_folders as rootPath (rootPath)}
                      <button
                        type="button"
                        class="root-chip"
                        title="Click to prefill remote path mapping"
                        disabled={previewing || executing}
                        onclick={() => addPathMappingRow(rootPath)}
                      >
                        <span class="material-icons" aria-hidden="true">folder</span>
                        <code>{rootPath}</code>
                        <span class="chip-action">+ map</span>
                      </button>
                    {/each}
                  </div>
                {/if}
              </div>
            </section>
          {/if}

          <!-- Step 2 Execution Completion Telemetry -->
          {#if executeResult}
            <section
              class="telemetry-panel success-panel"
              aria-label="Migration completion telemetry"
            >
              <div class="telemetry-header">
                <div class="verified-server">
                  <Badge variant="success" noDot={false}>IMPORTED</Badge>
                  <strong class="server-name">Embedded Library Updated</strong>
                </div>
                <span class="step-tag success-tag">COMMITTED</span>
              </div>

              <div class="metrics-grid">
                <div class="metric-cell">
                  <small>ROOT FOLDERS</small>
                  <b>{executeResult.root_folders_imported}</b>
                </div>
                <div class="metric-cell">
                  <small>PROFILES</small>
                  <b>{executeResult.profiles_imported}</b>
                </div>
                <div class="metric-cell">
                  <small>MOVIES</small>
                  <b>{executeResult.movies_imported}</b>
                </div>
                <div class="metric-cell">
                  <small>SERIES</small>
                  <b>{executeResult.series_imported}</b>
                </div>
                <div class="metric-cell">
                  <small>EPISODES</small>
                  <b>{executeResult.episodes_imported}</b>
                </div>
                <div class="metric-cell">
                  <small>FILES LINKED</small>
                  <b>{executeResult.files_linked}</b>
                </div>
                <div class="metric-cell">
                  <small>WANTED QUEUED</small>
                  <b>{executeResult.wanted_queued}</b>
                </div>
              </div>
            </section>
          {/if}

          {#if executeResult && mediaPlugin}
            {@const plugin = pluginsStore.pluginOf(mediaPlugin)}
            {#if plugin}
              <h3>Connect {plugin.name}</h3>
              <PluginInstanceForm
                {plugin}
                onDone={() => {
                  mediaPlugin = '';
                  toasts.success(`${plugin.name} saved.`);
                }}
                onCancel={() => (mediaPlugin = '')}
              />
            {/if}
          {:else}
            <div class="workflow-actions">
              {#if executeResult}
                <Button
                  disabled={loadingMedia}
                  onclick={() => {
                    resetSource(arrKind === 'radarr' ? 'sonarr' : 'radarr');
                    heading?.focus();
                  }}>Import from {arrKind === 'radarr' ? 'Sonarr' : 'Radarr'}</Button
                >
                {#each ['Jellyfin', 'Emby'] as name (name)}
                  <Button
                    variant="secondary"
                    disabled={loadingMedia}
                    onclick={() => void openMedia(name.toLowerCase())}>Add {name}</Button
                  >
                {/each}
              {:else if previewResult}
                <Button
                  variant="secondary"
                  disabled={executing}
                  onclick={() => {
                    previewResult = null;
                    arrError = '';
                    heading?.focus();
                  }}>Back</Button
                >
                <Button
                  variant="primary"
                  icon="download_done"
                  loading={executing}
                  disabled={executing}
                  onclick={() => void handleExecuteMigration()}>Import into Flasharr</Button
                >
              {:else}
                <Button
                  variant="primary"
                  icon="network_check"
                  loading={previewing}
                  disabled={previewing}
                  onclick={() => void handlePreviewMigration()}>Test connection and preview</Button
                >
              {/if}
            </div>
          {/if}
        </div>
      </article>
    {/if}

    <!-- Card 2: Existing-Disk Media Folder Adoption -->
    {#if workflowFocus === 'disk'}
      <article class="bento-card migration-card" aria-labelledby="disk-adoption-heading">
        <div class="bento-head cyan-accent">
          <span class="material-icons" aria-hidden="true">radar</span>
          <h2 id="disk-adoption-heading">EXISTING-DISK MEDIA FOLDER ADOPTION</h2>
        </div>

        <div class="card-hero">
          <div class="hero-halftone accent-halftone" aria-hidden="true"></div>
          <p class="hero-copy">
            Walk existing movie and TV folders on disk, verify MKV/MP4 stream headers with
            Flasharr's built-in container probe, link <code>.vi</code> and <code>.en</code> sidecar subtitles,
            and adopt titles idempotently without moving or duplicating files.
          </p>
        </div>

        <div class="card-body">
          <!-- Scope Selector -->
          <div class="field-group">
            <span class="field-label" id="disk-scope-label">
              <span class="material-icons" aria-hidden="true">filter_center_focus</span>SCAN SCOPE
            </span>
            <div
              class="segmented-grid scope-grid"
              role="radiogroup"
              aria-labelledby="disk-scope-label"
            >
              {#each DISK_SCAN_SCOPE_OPTIONS as option (option.value)}
                {@const selected = scanScope === option.value}
                <button
                  id={`disk-scan-scope-radio-${option.value}`}
                  type="button"
                  class="segment-btn scope-btn"
                  class:selected
                  role="radio"
                  aria-checked={selected}
                  tabindex={selected ? 0 : -1}
                  disabled={scanningDisk}
                  onclick={() => {
                    scanScope = option.value;
                    scanError = '';
                  }}
                  onkeydown={handleScanScopeKeydown}
                >
                  <span class="scope-head">
                    <span class="material-icons" aria-hidden="true">{option.icon}</span>
                    <b>{option.label}</b>
                  </span>
                  <span class="scope-summary">{option.summary}</span>
                </button>
              {/each}
            </div>
          </div>

          <!-- Optional Custom Folder Path Override -->
          <label class="field-group" for="disk-scan-override">
            <span class="field-label">
              <span class="material-icons" aria-hidden="true">folder_special</span>CUSTOM FOLDER
              PATH OVERRIDE (OPTIONAL)
            </span>
            <input
              id="disk-scan-override"
              class="mono-input"
              type="text"
              bind:value={scanPathOverride}
              placeholder="/data/media/movies"
              autocomplete="off"
              spellcheck="false"
              disabled={scanningDisk}
              aria-invalid={!!scanError}
            />
            <span class="field-hint">
              Leave empty to scan all configured root folders matching the selected scope. Choose
              Movies Only or Series Only when scanning an unregistered directory path.
            </span>
          </label>

          <!-- Inline Error Alert -->
          {#if scanError}
            <div class="status-banner error-banner" role="alert">
              <span class="material-icons" aria-hidden="true">error_outline</span>
              <p>{scanError}</p>
            </div>
          {/if}

          <!-- Disk Scan Telemetry & Unmatched Diagnostics -->
          {#if scanResult}
            <section class="telemetry-panel success-panel" aria-label="Disk adoption summary">
              <div class="telemetry-header">
                <div class="verified-server">
                  <Badge variant="success" noDot={false}>SCAN COMPLETE</Badge>
                  <strong class="server-name">Catalog &amp; Sidecars Synchronized</strong>
                </div>
                <span class="step-tag success-tag">IDEMPOTENT</span>
              </div>

              <div class="metrics-grid">
                <div class="metric-cell">
                  <small>ADOPTED MOVIES</small>
                  <b>{scanResult.movies_adopted}</b>
                </div>
                <div class="metric-cell">
                  <small>ADOPTED SERIES</small>
                  <b>{scanResult.series_adopted}</b>
                </div>
                <div class="metric-cell">
                  <small>EPISODES LINKED</small>
                  <b>{scanResult.episodes_linked}</b>
                </div>
                <div class="metric-cell">
                  <small>ADOPTED FILES</small>
                  <b>{scanResult.files_adopted}</b>
                </div>
                <div class="metric-cell">
                  <small>.VI / .EN SUBTITLES</small>
                  <b>{scanResult.subtitles_linked}</b>
                </div>
                <div class="metric-cell">
                  <small>SKIPPED EXISTING</small>
                  <b>{scanResult.skipped_existing}</b>
                </div>
              </div>

              <!-- Expandable Unmatched File Diagnostics -->
              <div class="unmatched-section">
                {#if scanResult.unmatched_files.length === 0}
                  <p class="unmatched-clean">
                    <span class="material-icons" aria-hidden="true">verified</span>
                    0 unmatched files. Every candidate video file on disk resolved cleanly.
                  </p>
                {:else}
                  <button
                    type="button"
                    class="unmatched-toggle"
                    aria-expanded={unmatchedExpanded}
                    aria-controls="unmatched-diagnostics-list"
                    onclick={() => {
                      unmatchedExpanded = !unmatchedExpanded;
                    }}
                  >
                    <span class="unmatched-toggle-label">
                      <span class="material-icons" aria-hidden="true">troubleshoot</span>
                      <span>Unmatched file diagnostics ({scanResult.unmatched_files.length})</span>
                    </span>
                    <span
                      class="material-icons chevron"
                      class:open={unmatchedExpanded}
                      aria-hidden="true"
                    >
                      expand_more
                    </span>
                  </button>

                  {#if unmatchedExpanded}
                    <ul id="unmatched-diagnostics-list" class="unmatched-list">
                      {#each scanResult.unmatched_files as item (item.path)}
                        <li class="unmatched-item">
                          <div class="unmatched-top">
                            <Badge variant="warning" size="xs">{item.kind}</Badge>
                            {#if item.parsed_title}
                              <span class="parsed-guess">
                                Parsed: {item.parsed_title}{item.parsed_year
                                  ? ` (${item.parsed_year})`
                                  : ''}
                              </span>
                            {/if}
                          </div>
                          <code class="unmatched-path">{item.path}</code>
                          <p class="unmatched-reason">{item.reason}</p>
                        </li>
                      {/each}
                    </ul>
                  {/if}
                {/if}
              </div>
            </section>
          {/if}

          <!-- Scan Action -->
          <div class="workflow-actions single-action">
            <Button
              variant="primary"
              accent="var(--cui-primary)"
              icon="document_scanner"
              width="100%"
              loading={scanningDisk}
              disabled={scanningDisk}
              onclick={() => void handleDiskScan()}
            >
              Scan &amp; Adopt Existing Media
            </Button>
          </div>
        </div>
      </article>
    {/if}
  </div>
</div>

<style>
  .migration-workspace {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-sm);
    min-width: 0;
  }

  .migration-focus-bar {
    display: inline-flex;
    flex-wrap: wrap;
    align-items: center;
    align-self: flex-start;
    gap: 4px;
    padding: 4px;
    background: var(--cui-input-bg);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-control, 8px);
  }

  .focus-pill {
    min-height: 36px;
    padding: 0 0.8rem;
    border: 1px solid transparent;
    border-radius: 6px;
    background: transparent;
    color: var(--cui-text-secondary);
    font: 700 0.72rem/1 var(--cui-font-mono);
    cursor: pointer;
    transition:
      background var(--cui-duration-fast) var(--cui-ease-standard),
      color var(--cui-duration-fast) var(--cui-ease-standard),
      border-color var(--cui-duration-fast) var(--cui-ease-standard);
  }

  .focus-pill:hover:not(.active) {
    color: var(--cui-text-primary);
    background: var(--cui-surface-hover);
  }

  .focus-pill.active {
    background: color-mix(in srgb, var(--cui-primary) 16%, var(--cui-surface-2));
    border-color: color-mix(in srgb, var(--cui-primary) 42%, transparent);
    color: var(--cui-primary);
  }

  .migration-grid {
    display: grid;
    grid-template-columns: minmax(0, 760px);
    gap: var(--cui-space-md);
    align-items: start;
    min-width: 0;
  }

  .mappings-disclosure summary {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--cui-space-sm);
    cursor: pointer;
    list-style: none;
  }

  .mappings-disclosure summary::-webkit-details-marker {
    display: none;
  }

  .mappings-disclosure summary small {
    font: 600 0.68rem/1.2 var(--cui-font-mono);
    color: var(--cui-text-tertiary);
  }

  .mappings-inner {
    margin-top: var(--cui-space-sm);
    padding-top: var(--cui-space-sm);
    border-top: 1px solid var(--cui-glass-border);
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-sm);
  }

  .migration-card {
    display: flex;
    flex-direction: column;
    min-width: 0;
    background: var(--cui-glass);
    border-color: color-mix(in srgb, var(--cui-primary) 24%, var(--cui-glass-border));
  }

  .migration-card .bento-head {
    border-left: none;
    background: linear-gradient(
      90deg,
      color-mix(in srgb, var(--cui-primary) 10%, transparent),
      transparent 75%
    );
  }

  .migration-card .bento-head h2 {
    flex: 1;
    margin: 0;
    color: var(--cui-text-primary);
    font-family: var(--cui-font-heading);
    font-size: 0.78rem;
    font-weight: 800;
    letter-spacing: 0.1em;
  }

  .card-hero {
    position: relative;
    overflow: hidden;
    padding: 0.9rem 1rem;
    border-bottom: 1px solid var(--cui-glass-border);
    background: linear-gradient(
      135deg,
      color-mix(in srgb, var(--cui-primary) 8%, var(--cui-surface-1)),
      var(--cui-surface-1) 70%
    );
  }

  .hero-halftone {
    position: absolute;
    inset: 0;
    background-image: radial-gradient(circle, var(--cui-primary) 1px, transparent 1px);
    background-size: 8px 8px;
    opacity: 0.035;
    pointer-events: none;
    mask-image: linear-gradient(to left, var(--cui-surface-0) 0%, transparent 70%);
    -webkit-mask-image: linear-gradient(to left, var(--cui-surface-0) 0%, transparent 70%);
  }

  .accent-halftone {
    background-image: radial-gradient(circle, var(--cui-secondary) 1px, transparent 1px);
  }

  .hero-copy {
    position: relative;
    margin: 0;
    max-width: 65ch;
    color: var(--cui-text-secondary);
    font-size: 0.8rem;
    line-height: 1.5;
    text-wrap: pretty;
  }

  .hero-copy code,
  .field-hint code {
    padding: 0.1rem 0.35rem;
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-input-bg);
    color: var(--cui-primary);
    font-family: var(--cui-font-mono);
    font-size: 0.74rem;
  }

  .card-body {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-md);
    padding: 1rem;
  }

  .field-group {
    display: flex;
    flex-direction: column;
    gap: 0.45rem;
    min-width: 0;
  }

  .field-label {
    display: inline-flex;
    align-items: center;
    gap: 0.35rem;
    color: var(--cui-text-tertiary);
    font: 700 0.68rem/1.2 var(--cui-font-mono);
    letter-spacing: 0.12em;
    text-transform: uppercase;
  }

  .field-label .material-icons {
    color: var(--cui-primary);
    font-size: 0.95rem;
  }

  .field-hint {
    margin: 0;
    color: var(--cui-text-tertiary);
    font-size: 0.74rem;
    line-height: 1.45;
  }

  .two-col-fields {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: var(--cui-space-sm);
  }

  .mono-input {
    width: 100%;
    min-width: 0;
    min-height: var(--cui-touch-min);
    padding: 0.55rem 0.7rem;
    border: 1px solid color-mix(in srgb, var(--cui-primary) 20%, var(--cui-glass-border));
    border-radius: var(--cui-radius-sm);
    background: var(--cui-input-bg);
    color: var(--cui-text-primary);
    font: 0.82rem/1.3 var(--cui-font-mono);
    transition:
      border-color var(--cui-duration-fast) var(--cui-ease-standard),
      box-shadow var(--cui-duration-fast) var(--cui-ease-standard);
  }

  .mono-input::placeholder {
    color: var(--cui-text-disabled);
  }

  .mono-input:focus-visible {
    outline: none;
    border-color: var(--cui-primary);
    box-shadow: 0 0 0 2px color-mix(in srgb, var(--cui-primary) 22%, transparent);
  }

  .mono-input:disabled {
    opacity: 0.55;
    cursor: not-allowed;
  }

  .secret-input-wrap {
    display: flex;
    align-items: stretch;
    gap: var(--cui-space-xxs);
  }

  .secret-input {
    flex: 1;
  }

  .icon-btn {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    min-width: var(--cui-touch-min);
    min-height: var(--cui-touch-min);
    padding: 0 0.6rem;
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-sm);
    background: var(--cui-surface-1);
    color: var(--cui-text-secondary);
    cursor: pointer;
    transition:
      color var(--cui-duration-fast) var(--cui-ease-standard),
      border-color var(--cui-duration-fast) var(--cui-ease-standard),
      background var(--cui-duration-fast) var(--cui-ease-standard);
  }

  .icon-btn:hover:not(:disabled) {
    border-color: color-mix(in srgb, var(--cui-primary) 45%, var(--cui-glass-border));
    background: var(--cui-surface-hover);
    color: var(--cui-text-primary);
  }

  .icon-btn:disabled {
    opacity: 0.45;
    cursor: not-allowed;
  }

  .remove-row-btn:hover:not(:disabled) {
    border-color: color-mix(in srgb, var(--cui-danger) 55%, var(--cui-glass-border));
    color: var(--cui-danger);
  }

  .segmented-grid {
    display: grid;
    gap: var(--cui-space-xs);
  }

  .scope-grid {
    grid-template-columns: repeat(3, minmax(0, 1fr));
  }

  .segment-btn {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 0.45rem;
    min-height: var(--cui-touch-min);
    padding: 0.6rem 0.75rem;
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-sm);
    background: var(--cui-surface-0);
    color: var(--cui-text-secondary);
    font: 700 0.75rem/1.2 var(--cui-font-mono);
    letter-spacing: 0.05em;
    cursor: pointer;
    transition:
      border-color var(--cui-duration-fast) var(--cui-ease-standard),
      background var(--cui-duration-fast) var(--cui-ease-standard),
      color var(--cui-duration-fast) var(--cui-ease-standard),
      box-shadow var(--cui-duration-fast) var(--cui-ease-standard);
  }

  .segment-btn .material-icons {
    font-size: 1rem;
    color: var(--cui-primary);
  }

  .segment-btn:hover:not(:disabled) {
    border-color: color-mix(in srgb, var(--cui-primary) 40%, var(--cui-glass-border));
    background: var(--cui-surface-hover);
    color: var(--cui-text-primary);
  }

  .segment-btn.selected {
    border-color: var(--cui-primary);
    background: color-mix(in srgb, var(--cui-primary) 12%, var(--cui-surface-0));
    color: var(--cui-text-primary);
    box-shadow: var(--cui-glow-primary);
  }

  .segment-btn:disabled {
    opacity: 0.5;
    cursor: not-allowed;
  }

  .scope-btn {
    flex-direction: column;
    align-items: flex-start;
    justify-content: flex-start;
    text-align: left;
    padding: 0.7rem;
  }

  .scope-head {
    display: flex;
    align-items: center;
    gap: 0.35rem;
    font: 800 0.72rem/1.2 var(--cui-font-mono);
  }

  .scope-summary {
    color: var(--cui-text-tertiary);
    font: 400 0.7rem/1.35 var(--cui-font-body);
    letter-spacing: normal;
  }

  .scope-btn.selected .scope-summary {
    color: var(--cui-text-secondary);
  }

  .toggle-row {
    position: relative;
    display: flex;
    align-items: flex-start;
    gap: 0.7rem;
    min-height: var(--cui-touch-min);
    padding: 0.65rem 0.75rem;
    border: 1px solid var(--cui-glass-border);
    background: color-mix(in srgb, var(--cui-surface-2) 70%, transparent);
    cursor: pointer;
    user-select: none;
  }

  .u433-in {
    position: absolute;
    width: 1px;
    height: 1px;
    margin: 0;
    opacity: 0;
    pointer-events: none;
  }

  .u433-cb {
    position: relative;
    flex: none;
    width: 22px;
    height: 22px;
    margin-top: 1px;
    display: grid;
    place-items: center;
    border-radius: var(--cui-radius-control, 6px);
    background: var(--cui-input-bg);
    color: var(--cui-surface-0);
    box-shadow: inset 0 0 0 1.75px
      color-mix(in srgb, var(--cui-primary) 38%, var(--cui-glass-border));
    transition:
      background-color 0.2s var(--cui-ease-standard),
      box-shadow 0.2s var(--cui-ease-standard),
      transform 0.1s var(--cui-ease-standard);
  }

  .u433-row:hover .u433-cb {
    box-shadow: inset 0 0 0 1.75px
      color-mix(in srgb, var(--cui-primary) 70%, var(--cui-glass-border));
  }

  .u433-row:active .u433-cb {
    transform: scale(0.88);
  }

  .u433-cb svg {
    width: 14px;
    height: 14px;
    fill: none;
    stroke: currentColor;
    stroke-width: 3;
    stroke-linecap: round;
    stroke-linejoin: round;
  }

  .u433-cb path {
    stroke-dasharray: 22;
    stroke-dashoffset: 22;
    transition: stroke-dashoffset 0.12s var(--cui-ease-standard);
  }

  .u433-in:checked + .u433-cb {
    background: var(--cui-primary);
    box-shadow: inset 0 0 0 1.75px var(--cui-primary);
    animation: u433-bounce 0.5s cubic-bezier(0.3, 1.6, 0.5, 1);
  }

  .u433-in:checked + .u433-cb path {
    stroke-dashoffset: 0;
    transition: stroke-dashoffset 0.32s var(--cui-ease-standard) 0.08s;
  }

  .u433-in:focus-visible + .u433-cb {
    outline: 2px solid var(--cui-primary);
    outline-offset: 3px;
  }

  .u433-in:disabled + .u433-cb {
    opacity: 0.45;
  }

  @keyframes u433-bounce {
    0% {
      transform: scale(0.8);
    }
    45% {
      transform: scale(1.14);
    }
    100% {
      transform: none;
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .u433-cb,
    .u433-cb path {
      transition: none;
    }
    .u433-in:checked + .u433-cb {
      animation: none;
    }
  }

  .toggle-copy {
    display: flex;
    flex-direction: column;
    gap: 0.2rem;
  }

  .toggle-title {
    color: var(--cui-text-primary);
    font-size: 0.82rem;
    font-weight: 600;
  }

  .toggle-hint {
    color: var(--cui-text-tertiary);
    font-size: 0.73rem;
    line-height: 1.35;
  }

  .mappings-box {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-sm);
    padding: 0.85rem;
    border: 1px solid var(--cui-glass-border);
    background: color-mix(in srgb, var(--cui-surface-1) 80%, transparent);
  }

  .mappings-header {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: var(--cui-space-sm);
  }

  .mappings-heading-copy {
    flex: 1;
    min-width: 0;
  }

  .mappings-add-wrap {
    flex-shrink: 0;
  }

  .mapping-rows {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-xs);
  }

  .mapping-row {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto minmax(0, 1fr) auto;
    align-items: center;
    gap: 0.45rem;
  }

  .mapping-arrow {
    color: var(--cui-primary);
    font-size: 1rem;
  }

  .status-banner {
    display: flex;
    align-items: flex-start;
    gap: 0.55rem;
    padding: 0.75rem 0.85rem;
    border: 1px solid var(--cui-glass-border);
    font-size: 0.8rem;
    line-height: 1.45;
  }

  .status-banner p {
    margin: 0;
    flex: 1;
  }

  .error-banner {
    border-color: color-mix(in srgb, var(--cui-danger) 42%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-danger) 10%, var(--cui-surface-1));
    color: var(--cui-danger);
  }

  .error-banner .material-icons {
    font-size: 1.1rem;
    color: var(--cui-danger);
  }

  .telemetry-panel {
    display: flex;
    flex-direction: column;
    gap: 0.75rem;
    padding: 0.9rem;
    border: 1px solid color-mix(in srgb, var(--cui-primary) 30%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-primary) 5%, var(--cui-surface-1));
  }

  .success-panel {
    border-color: color-mix(in srgb, var(--cui-secondary) 32%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-secondary) 6%, var(--cui-surface-1));
  }

  .telemetry-header {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 0.5rem;
  }

  .verified-server {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.5rem;
  }

  .server-name {
    color: var(--cui-text-primary);
    font-family: var(--cui-font-heading);
    font-size: 0.9rem;
    font-weight: 700;
  }

  .server-version,
  .step-tag {
    color: var(--cui-text-tertiary);
    font: 700 0.7rem/1 var(--cui-font-mono);
    letter-spacing: 0.08em;
  }

  .success-tag {
    color: var(--cui-secondary);
  }

  .metrics-grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(112px, 1fr));
    gap: 0.5rem;
  }

  .metric-cell {
    display: flex;
    flex-direction: column;
    gap: 0.25rem;
    padding: 0.55rem 0.65rem;
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-surface-0);
  }

  .metric-cell small {
    color: var(--cui-text-tertiary);
    font: 700 0.62rem/1.1 var(--cui-font-mono);
    letter-spacing: 0.1em;
  }

  .metric-cell b {
    color: var(--cui-text-primary);
    font: 800 1.05rem/1.1 var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
  }

  .roots-list {
    display: flex;
    flex-direction: column;
    gap: 0.45rem;
  }

  .roots-caption {
    color: var(--cui-text-tertiary);
    font: 700 0.64rem/1.1 var(--cui-font-mono);
    letter-spacing: 0.1em;
  }

  .root-chips {
    display: flex;
    flex-wrap: wrap;
    gap: 0.4rem;
  }

  .root-chip {
    display: inline-flex;
    align-items: center;
    gap: 0.35rem;
    min-height: 36px;
    padding: 0.3rem 0.6rem;
    border: 1px solid color-mix(in srgb, var(--cui-primary) 26%, var(--cui-glass-border));
    background: var(--cui-surface-0);
    color: var(--cui-text-primary);
    font: 0.75rem/1.2 var(--cui-font-mono);
    cursor: pointer;
    transition:
      border-color var(--cui-duration-fast) var(--cui-ease-standard),
      background var(--cui-duration-fast) var(--cui-ease-standard);
  }

  .root-chip:hover:not(:disabled) {
    border-color: var(--cui-primary);
    background: var(--cui-surface-hover);
  }

  .root-chip .material-icons {
    font-size: 0.9rem;
    color: var(--cui-primary);
  }

  .root-chip code {
    font-family: inherit;
  }

  .chip-action {
    color: var(--cui-primary);
    font-size: 0.66rem;
    font-weight: 700;
    letter-spacing: 0.06em;
    text-transform: uppercase;
  }

  .unmatched-section {
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
    padding-top: 0.35rem;
    border-top: 1px solid var(--cui-glass-border);
  }

  .unmatched-clean {
    display: flex;
    align-items: center;
    gap: 0.4rem;
    margin: 0;
    color: var(--cui-secondary);
    font-size: 0.78rem;
  }

  .unmatched-clean .material-icons {
    font-size: 1rem;
  }

  .unmatched-toggle {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 0.5rem;
    width: 100%;
    min-height: var(--cui-touch-min);
    padding: 0.5rem 0.7rem;
    border: 1px solid color-mix(in srgb, var(--cui-gold) 32%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-gold) 7%, var(--cui-surface-0));
    color: var(--cui-text-primary);
    font: 700 0.74rem/1.2 var(--cui-font-mono);
    letter-spacing: 0.04em;
    cursor: pointer;
  }

  .unmatched-toggle:hover {
    border-color: var(--cui-gold);
  }

  .unmatched-toggle-label {
    display: inline-flex;
    align-items: center;
    gap: 0.4rem;
  }

  .unmatched-toggle-label .material-icons {
    color: var(--cui-gold);
    font-size: 1rem;
  }

  .chevron {
    transition: transform var(--cui-duration-fast) var(--cui-ease-standard);
  }

  .chevron.open {
    transform: rotate(180deg);
  }

  .unmatched-list {
    display: flex;
    flex-direction: column;
    gap: 0.45rem;
    max-height: 260px;
    overflow-y: auto;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .unmatched-item {
    display: flex;
    flex-direction: column;
    gap: 0.25rem;
    padding: 0.6rem 0.7rem;
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-surface-0);
  }

  .unmatched-top {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.45rem;
  }

  .parsed-guess {
    color: var(--cui-text-secondary);
    font: 600 0.72rem/1.2 var(--cui-font-mono);
  }

  .unmatched-path {
    color: var(--cui-text-primary);
    font: 0.74rem/1.35 var(--cui-font-mono);
    word-break: break-all;
  }

  .unmatched-reason {
    margin: 0;
    color: var(--cui-text-tertiary);
    font-size: 0.73rem;
    line-height: 1.35;
  }

  .workflow-actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--cui-space-sm);
    margin-top: auto;
    padding-top: 0.25rem;
  }

  .single-action {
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

  @media (max-width: 1120px) {
    .migration-grid {
      grid-template-columns: 1fr;
    }
  }

  @media (max-width: 680px) {
    .two-col-fields,
    .scope-grid {
      grid-template-columns: 1fr;
    }

    .mapping-row {
      grid-template-columns: 1fr;
    }

    .mapping-arrow {
      display: none;
    }

    .mappings-header {
      flex-direction: column;
      align-items: stretch;
    }
  }
</style>
