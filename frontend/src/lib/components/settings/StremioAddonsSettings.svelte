<script lang="ts">
  import { onMount } from 'svelte';
  import { Badge, Button, Modal } from '@media-set/core-ui';
  import { toasts } from '$lib/stores/toasts';
  import { get, post, put, del } from '$lib/api/client';
  import { ApiError } from '$lib/api/errors';
  import type { CreatePluginInstance } from '$lib/api/generated/CreatePluginInstance';
  import type { HealthCheckDto } from '$lib/api/generated/HealthCheckDto';
  import type { InspectStremioManifestRequest } from '$lib/api/generated/InspectStremioManifestRequest';
  import type { PluginInstanceDto } from '$lib/api/generated/PluginInstanceDto';
  import type { ProviderStatusDto } from '$lib/api/generated/ProviderStatusDto';
  import type { StremioManifestPreviewDto } from '$lib/api/generated/StremioManifestPreviewDto';
  import type { StremioSyncResponseDto } from '$lib/api/generated/StremioSyncResponseDto';
  import type { UpdatePluginInstance } from '$lib/api/generated/UpdatePluginInstance';
  import {
    STREMIO_PRESETS,
    addonMonogram,
    formatIdPrefixPills,
    formatMediaTypePills,
    formatResourcePills,
    getDebridConfigStatus,
    instanceToStremioAddon,
    isStremioPresetInstalled,
    normalizeStremioInstallUrl,
    previewToSettingsPayload,
    reorderAddonList,
    sortStremioAddons,
    type StremioAddonView,
    type StremioPreset,
  } from './stremioAddonHelpers';

  const STREMIO_PLUGIN = 'stremio';

  let showAddModal = $state(false);
  let inspectedAddonId = $state<string | null>(null);
  let pendingDelete = $state<StremioAddonView | null>(null);

  let installUrl = $state('');
  let addons = $state<StremioAddonView[]>([]);
  let instances = $state<PluginInstanceDto[]>([]);
  let healthById = $state<Record<string, HealthCheckDto>>({});
  let preview = $state<StremioManifestPreviewDto | null>(null);
  let previewNormalizedUrl = $state('');

  let message = $state('');
  let messageIsError = $state(false);
  let modalMessage = $state('');
  let modalMessageIsError = $state(false);
  let detailMessage = $state('');
  let detailMessageIsError = $state(false);
  let deleteError = $state('');

  let busy = $state(false);
  let refreshing = $state(false);
  let rowBusyId = $state<string | null>(null);
  let syncingIds = $state<string[]>([]);
  let failedLogos = $state<string[]>([]);
  let previewLogoFailed = $state(false);

  const inspectedAddon = $derived(
    inspectedAddonId ? (addons.find((item) => item.id === inspectedAddonId) ?? null) : null,
  );
  const inspectedIndex = $derived(
    inspectedAddonId ? addons.findIndex((item) => item.id === inspectedAddonId) : -1,
  );

  // Tracks legacy addons already queued for one-shot manifest enrichment (zero polling).
  const attemptedLegacySyncIds: Record<string, boolean> = {};

  function setMessage(text: string, isError = false, toast = false) {
    message = text;
    messageIsError = isError;
    if (toast && text) {
      if (isError) toasts.error(text);
      else toasts.success(text);
    }
  }

  function setModalFeedback(text: string, isError = false, toast = false) {
    modalMessage = text;
    modalMessageIsError = isError;
    if (toast && text) {
      if (isError) toasts.error(text);
      else toasts.success(text);
    }
  }

  function openAddModal() {
    installUrl = '';
    preview = null;
    previewNormalizedUrl = '';
    previewLogoFailed = false;
    modalMessage = '';
    modalMessageIsError = false;
    showAddModal = true;
  }

  function instanceFor(id: string): PluginInstanceDto | undefined {
    return instances.find((inst) => inst.id === id);
  }

  function applyUpdatedInstance(updated: PluginInstanceDto, latencyMs?: number) {
    const exists = instances.some((inst) => inst.id === updated.id);
    instances = exists
      ? instances.map((inst) => (inst.id === updated.id ? updated : inst))
      : [...instances, updated];
    addons = sortStremioAddons(instances.map(instanceToStremioAddon));
    if (typeof latencyMs === 'number') {
      const ver =
        typeof updated.settings.version === 'string' && updated.settings.version.trim()
          ? ` v${updated.settings.version.trim()}`
          : '';
      healthById = {
        ...healthById,
        [updated.id]: {
          healthy: true,
          message: `${updated.name}${ver}`,
          latency_ms: latencyMs,
        },
      };
    }
  }

  async function loadAddons(autoSyncLegacy = false) {
    try {
      const [allRes, statusRes] = await Promise.allSettled([
        get<PluginInstanceDto[]>('/api/plugin-instances'),
        get<ProviderStatusDto[]>('/api/providers/status'),
      ]);

      if (allRes.status === 'rejected') {
        throw allRes.reason;
      }

      const stremio = allRes.value.filter((inst) => inst.plugin === STREMIO_PLUGIN);
      instances = stremio;
      addons = sortStremioAddons(stremio.map(instanceToStremioAddon));
      failedLogos = [];

      if (statusRes.status === 'fulfilled') {
        const nextHealth: Record<string, HealthCheckDto> = { ...healthById };
        for (const entry of statusRes.value) {
          if (entry.plugin === STREMIO_PLUGIN && entry.last_check) {
            nextHealth[entry.instance_id] = entry.last_check;
          }
        }
        healthById = nextHealth;
      }

      if (autoSyncLegacy) {
        const unsynced = addons.filter(
          (addon) => addon.isLegacyUnsynced && !attemptedLegacySyncIds[addon.id],
        );
        for (const legacy of unsynced) {
          attemptedLegacySyncIds[legacy.id] = true;
          void syncAddonManifest(legacy.id, true);
        }
      }
    } catch (error) {
      setMessage(
        error instanceof Error
          ? error.message
          : 'Unable to load Stremio addons. Refresh the page or verify server connectivity.',
        true,
      );
    }
  }

  async function syncAddonManifest(id: string, silent = false): Promise<boolean> {
    if (syncingIds.includes(id)) return false;
    syncingIds = [...syncingIds, id];
    try {
      const res = await post<StremioSyncResponseDto>(
        `/api/plugin-instances/${encodeURIComponent(id)}/stremio-sync`,
      );
      applyUpdatedInstance(res.instance, res.manifest.latency_ms);
      healthById = {
        ...healthById,
        [id]: {
          healthy: true,
          message: res.manifest.version
            ? `${res.manifest.name} v${res.manifest.version}`
            : res.manifest.name,
          latency_ms: res.manifest.latency_ms,
        },
      };
      if (!silent) {
        toasts.success(`Synced ${res.manifest.name} (${res.manifest.latency_ms}ms)`);
      }
      return true;
    } catch (error) {
      const errMsg = error instanceof Error ? error.message : 'Manifest unreachable';
      healthById = {
        ...healthById,
        [id]: {
          healthy: false,
          message: errMsg,
          latency_ms: null,
        },
      };
      if (!silent) {
        setMessage(`Addon sync failed: ${errMsg}`, true, true);
      }
      return false;
    } finally {
      syncingIds = syncingIds.filter((item) => item !== id);
    }
  }

  function handleUrlPaste(event: ClipboardEvent) {
    const pasted = event.clipboardData?.getData('text')?.trim();
    if (!pasted) return;
    if (/^stremio:\/\//i.test(pasted)) {
      event.preventDefault();
      const normalized = normalizeStremioInstallUrl(pasted);
      installUrl = normalized ?? pasted;
      setModalFeedback('');
    }
  }

  async function pasteFromClipboard() {
    if (!navigator.clipboard?.readText) return;
    try {
      const clip = (await navigator.clipboard.readText()).trim();
      if (!clip) return;
      installUrl = normalizeStremioInstallUrl(clip) ?? clip;
      setModalFeedback('');
    } catch {
      setModalFeedback(
        'Clipboard read was blocked by the browser. Paste directly into the URL input.',
        true,
      );
    }
  }

  async function previewAddon(overrideUrl?: string) {
    const candidateUrl = (overrideUrl ?? installUrl).trim();
    const normalized = normalizeStremioInstallUrl(candidateUrl);
    if (!normalized) {
      setModalFeedback(
        'Invalid Stremio manifest URL. Paste an https://.../manifest.json or stremio://.../manifest.json URL.',
        true,
      );
      return;
    }

    installUrl = normalized;
    busy = true;
    previewLogoFailed = false;
    setModalFeedback('');
    try {
      const body: InspectStremioManifestRequest = { install_url: normalized };
      const inspected = await post<StremioManifestPreviewDto>(
        '/api/plugins/stremio/manifest',
        body,
      );
      preview = inspected;
      previewNormalizedUrl = normalized;
    } catch (error) {
      setModalFeedback(
        error instanceof Error
          ? error.message
          : 'Unable to fetch addon manifest. Verify the HTTPS URL is reachable.',
        true,
        true,
      );
    } finally {
      busy = false;
    }
  }

  async function installAddon() {
    if (!preview || !previewNormalizedUrl) return;
    busy = true;
    try {
      const nextPriority = addons.length;
      const body: CreatePluginInstance = {
        plugin: STREMIO_PLUGIN,
        name: preview.name,
        enabled: true,
        settings: previewToSettingsPayload(preview, nextPriority),
        secrets: { install_url: previewNormalizedUrl },
      };
      const created = await post<PluginInstanceDto>('/api/plugin-instances', body);
      const installedName = preview.name;
      const latency = preview.latency_ms;
      installUrl = '';
      preview = null;
      previewNormalizedUrl = '';
      showAddModal = false;
      applyUpdatedInstance(created, latency);
      setMessage(`${installedName} installed.`, false, true);
      await loadAddons(false);
    } catch (error) {
      if (error instanceof ApiError && error.code === 'conflict') {
        const text = `${preview?.name ?? 'Addon'} with this exact URL is already installed.`;
        setModalFeedback(text, true);
        toasts.warning(text);
        return;
      }
      setModalFeedback(
        error instanceof Error ? error.message : 'Unable to install Stremio addon.',
        true,
        true,
      );
    } finally {
      busy = false;
    }
  }

  async function testSingleAddon(addon: StremioAddonView) {
    rowBusyId = addon.id;
    setMessage('');
    detailMessage = '';
    detailMessageIsError = false;
    try {
      const ok = await syncAddonManifest(addon.id, true);
      const check = await post<HealthCheckDto>(
        `/api/plugin-instances/${encodeURIComponent(addon.id)}/test`,
      );
      healthById = {
        ...healthById,
        [addon.id]: check,
      };
      if (check.healthy && ok) {
        const ms = check.latency_ms !== null ? ` (${check.latency_ms}ms)` : '';
        detailMessage = `${addon.name} healthy${ms}`;
        toasts.success(detailMessage);
      } else if (!check.healthy) {
        detailMessage = `${addon.name}: ${check.message}`;
        detailMessageIsError = true;
        toasts.warning(detailMessage);
      }
    } catch (error) {
      const msg = error instanceof Error ? error.message : 'Health check failed.';
      detailMessage = `${addon.name}: ${msg}`;
      detailMessageIsError = true;
      setMessage(detailMessage, true, true);
    } finally {
      rowBusyId = null;
    }
  }

  async function refreshAll() {
    if (refreshing || addons.length === 0) return;
    refreshing = true;
    setMessage('');
    const queue = [...addons];
    const total = queue.length;
    let succeeded = 0;
    let failed = 0;
    const progressText = (done: number) =>
      `Syncing ${done}/${total} Stremio addons · ${succeeded} healthy, ${failed} failed`;
    const toastId = toasts.info(progressText(0), null);
    try {
      for (const addon of queue) {
        const synced = await syncAddonManifest(addon.id, true);
        try {
          const check = await post<HealthCheckDto>(
            `/api/plugin-instances/${encodeURIComponent(addon.id)}/test`,
          );
          healthById = { ...healthById, [addon.id]: check };
          if (synced && check.healthy) succeeded += 1;
          else failed += 1;
        } catch {
          failed += 1;
        }
        toasts.update(toastId, { message: progressText(succeeded + failed) });
      }
      toasts.update(toastId, {
        type: failed === 0 ? 'success' : 'warning',
        message: progressText(total),
        duration: 6000,
      });
      await loadAddons(false);
    } finally {
      refreshing = false;
    }
  }

  function pickPreset(preset: StremioPreset) {
    installUrl = preset.url;
    preview = null;
    setModalFeedback('');
    void previewAddon(preset.url);
  }

  async function toggleAddon(addon: StremioAddonView) {
    rowBusyId = addon.id;
    detailMessage = '';
    detailMessageIsError = false;
    try {
      const inst = instanceFor(addon.id);
      const updated = await put<PluginInstanceDto>(
        `/api/plugin-instances/${encodeURIComponent(addon.id)}`,
        {
          name: inst?.name ?? addon.name,
          enabled: !addon.enabled,
          settings: inst?.settings ?? {},
          secrets: {},
        } satisfies UpdatePluginInstance,
      );
      applyUpdatedInstance(updated);
    } catch (error) {
      const errText = error instanceof Error ? error.message : 'Unable to update addon state.';
      detailMessage = errText;
      detailMessageIsError = true;
      setMessage(errText, true);
    } finally {
      rowBusyId = null;
    }
  }

  async function moveAddon(addon: StremioAddonView, offset: number) {
    const res = reorderAddonList(addons, addon.id, offset);
    if (!res) return;
    addons = res.reordered;
    rowBusyId = addon.id;
    detailMessage = '';
    detailMessageIsError = false;
    try {
      await Promise.all(
        res.changedIds.map((id) => {
          const moved = res.reordered.find((x) => x.id === id)!;
          const inst = instanceFor(id);
          return put<PluginInstanceDto>(`/api/plugin-instances/${encodeURIComponent(id)}`, {
            name: inst?.name ?? moved.name,
            enabled: moved.enabled,
            settings: { ...(inst?.settings ?? {}), priority: moved.priority },
            secrets: {},
          } satisfies UpdatePluginInstance);
        }),
      );
      await loadAddons(false);
    } catch (error) {
      const errText = error instanceof Error ? error.message : 'Unable to persist priority.';
      detailMessage = errText;
      detailMessageIsError = true;
      setMessage(errText, true);
      await loadAddons(false);
    } finally {
      rowBusyId = null;
    }
  }

  async function deleteAddon() {
    if (!pendingDelete) return;
    const target = pendingDelete;
    busy = true;
    deleteError = '';
    try {
      const removedName = target.name;
      await del(`/api/plugin-instances/${encodeURIComponent(target.id)}`);
      if (inspectedAddonId === target.id) {
        inspectedAddonId = null;
      }
      pendingDelete = null;
      setMessage(`${removedName} removed.`, false, true);
      await loadAddons(false);
    } catch (error) {
      const errText = error instanceof Error ? error.message : 'Unable to delete Stremio addon.';
      deleteError = errText;
      setMessage(errText, true);
    } finally {
      busy = false;
    }
  }

  onMount(() => {
    void loadAddons(true);
  });
</script>

<section class="stremio-cluster" aria-labelledby="stremio-addons-title">
  <header class="cluster-header">
    <div class="cluster-title-row">
      <h3 id="stremio-addons-title">Stremio Stream &amp; Catalog Addons</h3>
      <Badge
        variant={addons.some((a) => a.enabled) ? 'success' : 'grey'}
        text={`${addons.filter((a) => a.enabled).length}/${addons.length} Active`}
        size="xs"
        noDot={!addons.some((a) => a.enabled)}
      />
    </div>

    <div class="cluster-actions">
      <Button
        variant="ghost"
        size="sm"
        icon="refresh"
        loading={refreshing}
        disabled={refreshing || busy || addons.length === 0}
        aria-label="Refresh addon manifests"
        onclick={refreshAll}
      >
        Test All
      </Button>
      <Button variant="secondary" size="sm" icon="add" onclick={openAddModal}>
        Add Stremio Addon
      </Button>
    </div>
  </header>

  {#if message}
    <p class="status-banner" class:error={messageIsError} role="status" aria-live="polite">
      {message}
    </p>
  {/if}

  <div class="addon-tile-grid" role="group" aria-label="Installed Stremio addons">
    {#each addons as addon, index (addon.id)}
      {@const resourcePills = formatResourcePills(addon.resources, addon.catalogCount)}
      {@const configStatus = getDebridConfigStatus({
        configurable: addon.configurable,
        configurationRequired: addon.configurationRequired,
        hasCustomConfig: addon.hasCustomConfig,
        transportHost: addon.transportHost,
        configureUrl: addon.configureUrl,
      })}
      {@const health = healthById[addon.id]}
      {@const isSyncing = syncingIds.includes(addon.id) || rowBusyId === addon.id}

      <article class="bento-card addon-tile" class:disabled={!addon.enabled}>
        <button
          type="button"
          class="tile-main-hit"
          aria-label={`Inspect and configure ${addon.name}`}
          onclick={() => {
            detailMessage = '';
            detailMessageIsError = false;
            inspectedAddonId = addon.id;
          }}
        >
          <div class="tile-head">
            <div class="addon-icon" aria-hidden="true">
              {#if addon.logo && !failedLogos.includes(addon.id)}
                <img
                  src={addon.logo}
                  alt=""
                  referrerpolicy="no-referrer"
                  onerror={() => (failedLogos = [...failedLogos, addon.id])}
                />
              {:else}
                <span class="addon-monogram">{addonMonogram(addon.name)}</span>
              {/if}
            </div>

            <div class="tile-title-block">
              <div class="tile-name-line">
                <strong>{addon.name}</strong>
                <span class="priority-pill" title="Resolution priority">#{index + 1}</span>
              </div>
              <span class="tile-host mono">
                {addon.transportHost || addon.manifestId || 'Stremio manifest'}
                {#if addon.version}· v{addon.version}{/if}
              </span>
            </div>

            {#if isSyncing}
              <span class="health-pill syncing">Syncing…</span>
            {:else if health}
              <span
                class="health-pill"
                class:ok={health.healthy}
                class:bad={!health.healthy}
                title={health.message}
              >
                <span class="health-dot" aria-hidden="true"></span>
                {#if health.healthy}
                  {health.latency_ms !== null ? `${health.latency_ms}ms` : 'Healthy'}
                {:else}
                  Offline
                {/if}
              </span>
            {:else}
              <span class="health-pill idle">{addon.enabled ? 'Enabled' : 'Disabled'}</span>
            {/if}
          </div>

          <div class="tile-pills">
            <span class="cap-pill config-{configStatus.kind}">{configStatus.label}</span>
            {#each resourcePills.slice(0, 3) as pill (pill.key)}
              <span class="cap-pill tone-{pill.tone}">{pill.label}</span>
            {/each}
          </div>
        </button>

        <div class="tile-controls">
          <label class="quick-toggle">
            <input
              type="checkbox"
              checked={addon.enabled}
              disabled={rowBusyId !== null}
              aria-label={`Toggle ${addon.name}`}
              onchange={() => toggleAddon(addon)}
            />
            <span>{addon.enabled ? 'Enabled' : 'Paused'}</span>
          </label>

          <div class="tile-mini-actions">
            <button
              type="button"
              class="mini-icon-btn"
              title="Move up in resolution priority"
              aria-label={`Move ${addon.name} up`}
              disabled={index === 0 || rowBusyId !== null}
              onclick={() => moveAddon(addon, -1)}
            >
              ↑
            </button>
            <button
              type="button"
              class="mini-icon-btn"
              title="Move down in resolution priority"
              aria-label={`Move ${addon.name} down`}
              disabled={index === addons.length - 1 || rowBusyId !== null}
              onclick={() => moveAddon(addon, 1)}
            >
              ↓
            </button>
            <button
              type="button"
              class="mini-icon-btn"
              title={`Details & options for ${addon.name}`}
              aria-label={`Configure ${addon.name}`}
              onclick={() => {
                detailMessage = '';
                detailMessageIsError = false;
                inspectedAddonId = addon.id;
              }}
            >
              <span class="material-icons" aria-hidden="true">tune</span>
            </button>
          </div>
        </div>
      </article>
    {/each}

    <!-- Authentic Sonarr/Radarr '+' Add Tile -->
    <button
      type="button"
      class="add-addon-tile"
      aria-label="Add Stremio Addon"
      onclick={openAddModal}
    >
      <span class="add-plus-circle" aria-hidden="true">
        <span class="material-icons">add</span>
      </span>
      <strong>Add Stremio Addon</strong>
      <span>Torrentio · Comet · MediaFusion · Manifest URL</span>
    </button>
  </div>
</section>

<!-- Modal 1: Add & Inspect Stremio Addon -->
<Modal
  open={showAddModal}
  onClose={() => {
    if (!busy) showAddModal = false;
  }}
  maxWidth="640px"
  accent="var(--cui-primary)"
  ariaLabel="Add Stremio Addon"
>
  {#snippet header()}
    <div class="modal-heading">
      <span class="material-icons modal-lead-icon" aria-hidden="true">extension</span>
      <div>
        <h3>Add Stremio Addon</h3>
        <p class="modal-sub">
          Pick a curated Debrid-ready preset or paste any <code>https://</code> /
          <code>stremio://</code> manifest URL to inspect before installing.
        </p>
      </div>
    </div>
    <button
      class="close-btn"
      type="button"
      aria-label="Close Add Stremio Addon dialog"
      disabled={busy}
      onclick={() => {
        showAddModal = false;
      }}
    >
      <span class="material-icons" aria-hidden="true">close</span>
    </button>
  {/snippet}

  <div class="add-modal-body">
    <div class="presets-box">
      <div class="presets-header">
        <span class="box-label">Curated Addon Presets</span>
        <span class="presets-hint">
          Use <strong>Configure ↗</strong> first to attach your TorBox / Debrid key, then paste the generated
          manifest URL below.
        </span>
      </div>
      <div class="presets-grid" role="group" aria-label="Curated Stremio addon presets">
        {#each STREMIO_PRESETS as preset (preset.name)}
          {@const installed = isStremioPresetInstalled(preset, addons)}
          <div class="preset-chip" class:installed>
            <button
              type="button"
              class="preset-pick"
              disabled={busy}
              title={`${preset.name} — ${preset.tagline}`}
              onclick={() => pickPreset(preset)}
            >
              <span class="preset-monogram" aria-hidden="true">{addonMonogram(preset.name)}</span>
              <span class="preset-name">{preset.name}</span>
              {#if installed}
                <span class="preset-installed-dot" title="Installed" aria-label="Installed"></span>
              {/if}
            </button>
            <a
              class="preset-configure"
              href={preset.configureUrl}
              target="_blank"
              rel="noreferrer external"
              title={`Open ${preset.name} Configure page in new tab`}
              aria-label={`Configure ${preset.name} in new tab`}
            >
              <span class="material-icons" aria-hidden="true">open_in_new</span>
            </a>
          </div>
        {/each}
      </div>
    </div>

    <form
      class="inspect-form"
      onsubmit={(event) => {
        event.preventDefault();
        void previewAddon();
      }}
    >
      <label class="box-label" for="stremio-install-url">Manifest URL</label>
      <div class="inspect-row">
        <div class="url-input-wrap">
          <input
            id="stremio-install-url"
            aria-label="Addon manifest URL"
            type="text"
            inputmode="url"
            spellcheck="false"
            bind:value={installUrl}
            onpaste={handleUrlPaste}
            placeholder="https://…/manifest.json or stremio://…/manifest.json"
            autocomplete="url"
            disabled={busy}
          />
          {#if installUrl.trim()}
            <button
              type="button"
              class="inline-url-tool"
              aria-label="Clear manifest URL"
              disabled={busy}
              onclick={() => {
                installUrl = '';
                preview = null;
                previewNormalizedUrl = '';
                setModalFeedback('');
              }}
            >
              <span class="material-icons" aria-hidden="true">close</span>
            </button>
          {:else}
            <button
              type="button"
              class="inline-url-tool paste-btn"
              aria-label="Paste manifest URL from clipboard"
              disabled={busy}
              onclick={pasteFromClipboard}
            >
              <span class="material-icons" aria-hidden="true">content_paste</span>
              <span>Paste</span>
            </button>
          {/if}
        </div>
        <Button
          type="submit"
          size="sm"
          variant="secondary"
          icon="manage_search"
          loading={busy && !preview}
          disabled={busy || !installUrl.trim()}
        >
          Inspect
        </Button>
      </div>
    </form>

    {#if modalMessage}
      <p class="status-banner" class:error={modalMessageIsError} role="alert">
        {modalMessage}
      </p>
    {/if}

    {#if preview}
      {@const item = preview}
      {@const previewResources = formatResourcePills(item.resources, item.catalog_count)}
      {@const previewTypes = formatMediaTypePills(item.types)}
      {@const previewPrefixes = formatIdPrefixPills(item.id_prefixes)}
      {@const previewConfig = getDebridConfigStatus({
        configurable: item.configurable,
        configurationRequired: item.configuration_required,
        hasCustomConfig: item.has_custom_config,
        transportHost: item.transport_host,
        configureUrl: item.configure_url,
      })}
      {@const sameIdInstalled = addons.some((existing) => existing.manifestId === item.manifest_id)}

      <div class="preview-card">
        <div class="preview-head">
          <div class="addon-icon" aria-hidden="true">
            {#if item.logo && !previewLogoFailed}
              <img
                src={item.logo}
                alt=""
                referrerpolicy="no-referrer"
                onerror={() => (previewLogoFailed = true)}
              />
            {:else}
              <span class="addon-monogram">{addonMonogram(item.name)}</span>
            {/if}
          </div>
          <div class="tile-title-block">
            <div class="tile-name-line">
              <strong>{item.name}</strong>
              {#if item.version}
                <span class="priority-pill">v{item.version}</span>
              {/if}
              <span class="health-pill ok">{item.latency_ms}ms</span>
            </div>
            <span class="tile-host mono">{item.manifest_id} · {item.transport_host}</span>
          </div>
        </div>

        <p class="modal-copy">
          {item.description || 'Verified Stremio stream provider manifest.'}
        </p>

        <div class="spec-grid">
          <div class="spec-row">
            <span class="spec-label">Debrid / Config</span>
            <div class="spec-pills">
              <span class="cap-pill config-{previewConfig.kind}">{previewConfig.label}</span>
            </div>
          </div>
          <div class="spec-row">
            <span class="spec-label">Resources</span>
            <div class="spec-pills">
              {#each previewResources as pill (pill.key)}
                <span class="cap-pill tone-{pill.tone}">{pill.label}</span>
              {/each}
            </div>
          </div>
          <div class="spec-row">
            <span class="spec-label">Media Types</span>
            <div class="spec-pills">
              {#each previewTypes as pill (pill.key)}
                <span class="cap-pill media-type">{pill.label}</span>
              {/each}
            </div>
          </div>
          {#if previewPrefixes.length > 0}
            <div class="spec-row">
              <span class="spec-label">ID Prefixes</span>
              <div class="spec-pills">
                {#each previewPrefixes as pill (pill.key)}
                  <span class="cap-pill id-prefix">{pill.label}</span>
                {/each}
              </div>
            </div>
          {/if}
        </div>

        {#if previewConfig.advisory}
          <div
            class="preview-advisory"
            class:urgent={previewConfig.kind === 'required'}
            role="note"
          >
            <p>{previewConfig.advisory}</p>
            {#if previewConfig.configureUrl}
              <a
                class="advisory-link"
                href={previewConfig.configureUrl}
                target="_blank"
                rel="noreferrer external"
              >
                <span>Open {item.name} Configure Page</span>
                <span class="material-icons" aria-hidden="true">open_in_new</span>
              </a>
            {/if}
          </div>
        {/if}

        {#if sameIdInstalled}
          <div class="preview-advisory" role="note">
            <p>
              An addon with ID <code>{item.manifest_id}</code> is already installed. Installing a second
              copy is supported when using a different Debrid provider configuration URL.
            </p>
          </div>
        {/if}
      </div>
    {/if}
  </div>

  {#snippet footer()}
    <div class="modal-footer-right">
      <Button
        variant="ghost"
        size="sm"
        disabled={busy}
        onclick={() => {
          showAddModal = false;
        }}
      >
        Cancel
      </Button>
      <Button
        variant="primary"
        size="sm"
        icon="download_done"
        loading={busy && Boolean(preview)}
        disabled={busy || !preview || !previewNormalizedUrl}
        onclick={installAddon}
      >
        Install Addon
      </Button>
    </div>
  {/snippet}
</Modal>

<!-- Modal 2: Addon Details & Configuration (Sonarr/Radarr Editor Footer) -->
{#if inspectedAddon}
  {@const addon = inspectedAddon}
  {@const resourcePills = formatResourcePills(addon.resources, addon.catalogCount)}
  {@const typePills = formatMediaTypePills(addon.types)}
  {@const prefixPills = formatIdPrefixPills(addon.idPrefixes)}
  {@const configStatus = getDebridConfigStatus({
    configurable: addon.configurable,
    configurationRequired: addon.configurationRequired,
    hasCustomConfig: addon.hasCustomConfig,
    transportHost: addon.transportHost,
    configureUrl: addon.configureUrl,
  })}
  {@const health = healthById[addon.id]}
  {@const isSyncing = syncingIds.includes(addon.id) || rowBusyId === addon.id}

  <Modal
    open={true}
    onClose={() => {
      inspectedAddonId = null;
    }}
    maxWidth="580px"
    accent="var(--cui-primary)"
    ariaLabel={`Configure ${addon.name}`}
  >
    {#snippet header()}
      <div class="modal-heading">
        <div class="addon-icon" aria-hidden="true">
          {#if addon.logo && !failedLogos.includes(addon.id)}
            <img
              src={addon.logo}
              alt=""
              referrerpolicy="no-referrer"
              onerror={() => (failedLogos = [...failedLogos, addon.id])}
            />
          {:else}
            <span class="addon-monogram">{addonMonogram(addon.name)}</span>
          {/if}
        </div>
        <div>
          <div class="tile-name-line">
            <h3>{addon.name}</h3>
            {#if addon.version}
              <span class="priority-pill">v{addon.version}</span>
            {/if}
            <span class="priority-pill">Priority #{inspectedIndex + 1}</span>
          </div>
          <p class="modal-sub mono">
            {addon.manifestId || 'stremio.addon'}
            {#if addon.transportHost}· {addon.transportHost}{/if}
          </p>
        </div>
      </div>
      <button
        class="close-btn"
        type="button"
        aria-label="Close addon details dialog"
        onclick={() => {
          inspectedAddonId = null;
        }}
      >
        <span class="material-icons" aria-hidden="true">close</span>
      </button>
    {/snippet}

    <div class="detail-modal-body">
      <div class="detail-control-bar">
        <label class="quick-toggle">
          <input
            type="checkbox"
            checked={addon.enabled}
            disabled={rowBusyId !== null}
            onchange={() => toggleAddon(addon)}
          />
          <span>{addon.enabled ? 'Enabled for Stream Resolution' : 'Disabled'}</span>
        </label>

        <div class="priority-controls">
          <span class="box-label">Order</span>
          <Button
            size="sm"
            variant="ghost"
            disabled={inspectedIndex <= 0 || rowBusyId !== null}
            onclick={() => moveAddon(addon, -1)}
          >
            ↑ Higher
          </Button>
          <Button
            size="sm"
            variant="ghost"
            disabled={inspectedIndex >= addons.length - 1 || rowBusyId !== null}
            onclick={() => moveAddon(addon, 1)}
          >
            ↓ Lower
          </Button>
        </div>
      </div>

      {#if addon.description}
        <p class="modal-copy">{addon.description}</p>
      {:else if addon.isLegacyUnsynced}
        <p class="modal-copy">
          Legacy addon entry — click <strong>Test</strong> below to fetch live manifest metadata.
        </p>
      {/if}

      <div class="spec-grid">
        <div class="spec-row">
          <span class="spec-label">Health</span>
          <div class="spec-pills">
            {#if health}
              <span class="health-pill" class:ok={health.healthy} class:bad={!health.healthy}>
                <span class="health-dot" aria-hidden="true"></span>
                {health.healthy
                  ? `${health.message}${health.latency_ms !== null ? ` (${health.latency_ms}ms)` : ''}`
                  : health.message}
              </span>
            {:else}
              <span class="health-pill idle">Not tested in this session</span>
            {/if}
          </div>
        </div>
        <div class="spec-row">
          <span class="spec-label">Debrid / Config</span>
          <div class="spec-pills">
            <span class="cap-pill config-{configStatus.kind}">{configStatus.label}</span>
          </div>
        </div>
        <div class="spec-row">
          <span class="spec-label">Resources</span>
          <div class="spec-pills">
            {#each resourcePills as pill (pill.key)}
              <span class="cap-pill tone-{pill.tone}">{pill.label}</span>
            {/each}
          </div>
        </div>
        <div class="spec-row">
          <span class="spec-label">Media Types</span>
          <div class="spec-pills">
            {#each typePills as pill (pill.key)}
              <span class="cap-pill media-type">{pill.label}</span>
            {/each}
          </div>
        </div>
        {#if prefixPills.length > 0}
          <div class="spec-row">
            <span class="spec-label">ID Prefixes</span>
            <div class="spec-pills">
              {#each prefixPills as pill (pill.key)}
                <span class="cap-pill id-prefix">{pill.label}</span>
              {/each}
            </div>
          </div>
        {/if}
      </div>

      {#if configStatus.advisory}
        <div class="preview-advisory" class:urgent={configStatus.kind === 'required'} role="note">
          <p>{configStatus.advisory}</p>
        </div>
      {/if}

      {#if detailMessage}
        <p
          class="status-banner"
          class:error={detailMessageIsError}
          role={detailMessageIsError ? 'alert' : 'status'}
        >
          {detailMessage}
        </p>
      {/if}
    </div>

    {#snippet footer()}
      <div class="modal-footer-split">
        <Button
          variant="danger"
          size="sm"
          icon="delete"
          disabled={rowBusyId !== null}
          onclick={() => {
            deleteError = '';
            pendingDelete = addon;
            inspectedAddonId = null;
          }}
        >
          Delete
        </Button>

        <div class="footer-right-group">
          <Button
            variant="secondary"
            size="sm"
            icon="network_check"
            loading={isSyncing}
            disabled={rowBusyId !== null || isSyncing}
            onclick={() => testSingleAddon(addon)}
          >
            Test
          </Button>
          {#if configStatus.configureUrl}
            <a
              class="external-config-link"
              href={configStatus.configureUrl}
              target="_blank"
              rel="noreferrer external"
            >
              <span>Configure</span>
              <span class="material-icons" aria-hidden="true">open_in_new</span>
            </a>
          {/if}
          <Button
            variant="primary"
            size="sm"
            onclick={() => {
              inspectedAddonId = null;
            }}
          >
            Done
          </Button>
        </div>
      </div>
    {/snippet}
  </Modal>
{/if}

<!-- Modal 3: Delete Addon Confirmation -->
{#if pendingDelete}
  {@const addon = pendingDelete}
  <Modal
    open={true}
    onClose={() => !busy && (pendingDelete = null)}
    maxWidth="440px"
    accent="var(--cui-danger)"
    ariaLabel={`Delete ${addon.name}`}
  >
    {#snippet header()}
      <div class="modal-heading danger">
        <span class="material-icons modal-lead-icon" aria-hidden="true">delete_outline</span>
        <h3>Delete {addon.name}?</h3>
      </div>
      <button
        class="close-btn"
        type="button"
        aria-label="Close delete confirmation"
        disabled={busy}
        onclick={() => (pendingDelete = null)}
      >
        <span class="material-icons" aria-hidden="true">close</span>
      </button>
    {/snippet}
    <div class="detail-modal-body">
      <p class="modal-copy">
        This removes <strong>{addon.name}</strong> and its encrypted install URL from Flasharr’s Stremio
        stream-resolution pipeline. Future searches will no longer query this addon.
      </p>
      {#if deleteError}
        <p class="status-banner error" role="alert">{deleteError}</p>
      {/if}
    </div>
    {#snippet footer()}
      <div class="modal-footer-right">
        <Button variant="ghost" size="sm" disabled={busy} onclick={() => (pendingDelete = null)}>
          Cancel
        </Button>
        <Button variant="danger" size="sm" icon="delete" loading={busy} onclick={deleteAddon}>
          Delete Addon
        </Button>
      </div>
    {/snippet}
  </Modal>
{/if}

<style>
  .stremio-cluster {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-sm);
    width: 100%;
    min-width: 0;
  }

  .cluster-header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: var(--cui-space-xs);
  }

  .cluster-title-row {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 0.55rem;
  }

  .cluster-title-row h3 {
    margin: 0;
    font-family: var(--cui-font-heading);
    font-size: 0.96rem;
    font-weight: 800;
    color: var(--cui-text-primary);
  }

  .cluster-actions {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 0.45rem;
  }

  .status-banner {
    margin: 0;
    padding: 0.5rem 0.75rem;
    border-radius: var(--cui-radius-control, 8px);
    border: 1px solid color-mix(in srgb, var(--cui-secondary) 36%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-secondary) 9%, var(--cui-surface-1));
    color: var(--cui-secondary);
    font-size: 0.76rem;
  }

  .status-banner.error {
    border-color: color-mix(in srgb, var(--cui-danger) 42%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-danger) 10%, var(--cui-surface-1));
    color: var(--cui-danger);
  }

  .addon-tile-grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(min(100%, 280px), 1fr));
    gap: var(--cui-space-sm);
  }

  .addon-tile {
    display: flex;
    flex-direction: column;
    justify-content: space-between;
    border-radius: var(--cui-radius-card, 12px);
    border: 1px solid color-mix(in srgb, var(--cui-primary) 22%, var(--cui-glass-border));
    background: var(--cui-surface-2);
    overflow: hidden;
    transition: border-color var(--cui-duration-fast) var(--cui-ease-standard);
  }

  .addon-tile:hover {
    border-color: color-mix(in srgb, var(--cui-primary) 52%, var(--cui-glass-border));
  }

  .addon-tile.disabled {
    opacity: 0.72;
    border-color: var(--cui-glass-border);
  }

  .tile-main-hit {
    display: flex;
    flex-direction: column;
    gap: 0.65rem;
    width: 100%;
    padding: 0.85rem 0.95rem 0.7rem;
    border: 0;
    background: transparent;
    color: inherit;
    text-align: left;
    cursor: pointer;
  }

  .tile-main-hit:focus-visible {
    outline: 2px solid var(--cui-primary);
    outline-offset: -2px;
  }

  .tile-head {
    display: flex;
    align-items: flex-start;
    gap: 0.6rem;
    width: 100%;
  }

  .addon-icon {
    width: 34px;
    height: 34px;
    border-radius: var(--cui-radius-control, 8px);
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-surface-1);
    display: grid;
    place-items: center;
    overflow: hidden;
    flex-shrink: 0;
  }

  .addon-icon img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }

  .addon-monogram {
    font: 800 0.74rem/1 var(--cui-font-mono);
    color: var(--cui-primary);
  }

  .tile-title-block {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .tile-name-line {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 0.35rem;
  }

  .tile-name-line strong,
  .tile-name-line h3 {
    margin: 0;
    font-family: var(--cui-font-heading);
    font-size: 0.88rem;
    font-weight: 700;
    color: var(--cui-text-primary);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .priority-pill {
    padding: 1px 6px;
    border-radius: var(--cui-radius-full);
    border: 1px solid color-mix(in srgb, var(--cui-primary) 34%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-primary) 10%, var(--cui-surface-0));
    color: var(--cui-primary);
    font: 700 0.64rem/1.3 var(--cui-font-mono);
  }

  .tile-host {
    font-size: 0.68rem;
    color: var(--cui-text-tertiary);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .mono {
    font-family: var(--cui-font-mono);
  }

  .health-pill {
    display: inline-flex;
    align-items: center;
    gap: 0.3rem;
    padding: 2px 7px;
    border-radius: var(--cui-radius-full);
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-surface-1);
    font: 700 0.64rem/1.3 var(--cui-font-mono);
    color: var(--cui-text-secondary);
    flex-shrink: 0;
  }

  .health-pill .health-dot {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: currentColor;
  }

  .health-pill.ok {
    border-color: color-mix(in srgb, var(--cui-secondary) 38%, var(--cui-glass-border));
    color: var(--cui-secondary);
  }

  .health-pill.bad {
    border-color: color-mix(in srgb, var(--cui-danger) 42%, var(--cui-glass-border));
    color: var(--cui-danger);
  }

  .health-pill.syncing {
    color: var(--cui-primary);
  }

  .tile-pills {
    display: flex;
    flex-wrap: wrap;
    gap: 0.3rem;
  }

  .cap-pill {
    display: inline-flex;
    align-items: center;
    padding: 2px 8px;
    border-radius: var(--cui-radius-full);
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-surface-1);
    color: var(--cui-text-secondary);
    font: 700 0.64rem/1.3 var(--cui-font-mono);
  }

  .cap-pill.config-configured,
  .cap-pill.tone-stream {
    border-color: color-mix(in srgb, var(--cui-secondary) 36%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-secondary) 10%, var(--cui-surface-0));
    color: var(--cui-secondary);
  }

  .cap-pill.config-required {
    border-color: color-mix(in srgb, var(--cui-danger) 42%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-danger) 10%, var(--cui-surface-0));
    color: var(--cui-danger);
  }

  .cap-pill.config-optional {
    border-color: color-mix(in srgb, var(--cui-gold) 42%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-gold) 10%, var(--cui-surface-0));
    color: var(--cui-gold);
  }

  .cap-pill.tone-catalog,
  .cap-pill.tone-subtitles {
    border-color: color-mix(in srgb, var(--cui-primary) 34%, var(--cui-glass-border));
    color: var(--cui-primary);
  }

  .tile-controls {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 0.45rem;
    padding: 0.5rem 0.95rem;
    border-top: 1px solid var(--cui-glass-border);
    background: color-mix(in srgb, var(--cui-surface-1) 75%, transparent);
  }

  .quick-toggle {
    display: inline-flex;
    align-items: center;
    gap: 0.4rem;
    font: 700 0.7rem/1.2 var(--cui-font-mono);
    color: var(--cui-text-secondary);
    cursor: pointer;
    user-select: none;
  }

  .quick-toggle input {
    accent-color: var(--cui-primary);
    cursor: pointer;
  }

  .tile-mini-actions {
    display: flex;
    align-items: center;
    gap: 0.25rem;
  }

  .mini-icon-btn {
    display: grid;
    place-items: center;
    width: 28px;
    height: 28px;
    padding: 0;
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-sm, 6px);
    background: var(--cui-surface-2);
    color: var(--cui-text-secondary);
    font: 700 0.75rem/1 var(--cui-font-mono);
    cursor: pointer;
  }

  .mini-icon-btn:hover:not(:disabled) {
    color: var(--cui-primary);
    border-color: var(--cui-primary);
  }

  .mini-icon-btn:disabled {
    opacity: 0.35;
    cursor: not-allowed;
  }

  .mini-icon-btn .material-icons {
    font-size: 0.95rem;
  }

  .add-addon-tile {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 0.35rem;
    min-height: 146px;
    padding: 1rem;
    border: 1.5px dashed color-mix(in srgb, var(--cui-primary) 38%, var(--cui-glass-border));
    border-radius: var(--cui-radius-card, 12px);
    background: color-mix(in srgb, var(--cui-primary) 4%, var(--cui-surface-1));
    color: var(--cui-text-primary);
    cursor: pointer;
    text-align: center;
    transition:
      border-color var(--cui-duration-fast) var(--cui-ease-standard),
      background var(--cui-duration-fast) var(--cui-ease-standard);
  }

  .add-addon-tile:hover {
    border-color: var(--cui-primary);
    background: color-mix(in srgb, var(--cui-primary) 9%, var(--cui-surface-2));
  }

  .add-plus-circle {
    width: 34px;
    height: 34px;
    border-radius: 50%;
    display: grid;
    place-items: center;
    border: 1px solid color-mix(in srgb, var(--cui-primary) 45%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-primary) 12%, var(--cui-surface-0));
    color: var(--cui-primary);
  }

  .add-addon-tile strong {
    font-family: var(--cui-font-heading);
    font-size: 0.86rem;
  }

  .add-addon-tile > span:last-child {
    font-size: 0.72rem;
    color: var(--cui-text-secondary);
  }

  /* ── Modals ── */
  .modal-heading {
    display: flex;
    align-items: flex-start;
    gap: 0.65rem;
    min-width: 0;
  }

  .modal-heading h3 {
    margin: 0;
    font-family: var(--cui-font-heading);
    font-size: var(--cui-text-lg);
    font-weight: 700;
    color: var(--cui-text-primary);
  }

  .modal-lead-icon {
    color: var(--cui-primary);
    font-size: 1.3rem;
    margin-top: 2px;
  }

  .modal-heading.danger .modal-lead-icon {
    color: var(--cui-danger);
  }

  .modal-sub {
    margin: 3px 0 0;
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
    line-height: 1.4;
  }

  .add-modal-body,
  .detail-modal-body {
    display: flex;
    flex-direction: column;
    gap: 0.9rem;
  }

  .box-label {
    font: 700 0.7rem/1.2 var(--cui-font-mono);
    letter-spacing: 0.06em;
    text-transform: uppercase;
    color: var(--cui-text-secondary);
  }

  .presets-box {
    display: flex;
    flex-direction: column;
    gap: 0.55rem;
    padding: 0.75rem;
    border-radius: var(--cui-radius-control, 8px);
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-surface-1);
  }

  .presets-header {
    display: flex;
    flex-direction: column;
    gap: 3px;
  }

  .presets-hint {
    font-size: 0.73rem;
    color: var(--cui-text-secondary);
    line-height: 1.4;
  }

  .presets-grid {
    display: flex;
    flex-wrap: wrap;
    gap: 0.4rem;
  }

  .preset-chip {
    display: inline-flex;
    align-items: center;
    border-radius: var(--cui-radius-control, 8px);
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-surface-2);
    overflow: hidden;
  }

  .preset-chip.installed {
    border-color: color-mix(in srgb, var(--cui-secondary) 40%, var(--cui-glass-border));
  }

  .preset-pick {
    display: inline-flex;
    align-items: center;
    gap: 0.4rem;
    height: 32px;
    padding: 0 0.65rem;
    border: 0;
    background: transparent;
    color: var(--cui-text-primary);
    font: 700 0.74rem/1 var(--cui-font-body);
    cursor: pointer;
  }

  .preset-pick:hover:not(:disabled) {
    color: var(--cui-primary);
  }

  .preset-monogram {
    font: 800 0.64rem/1 var(--cui-font-mono);
    color: var(--cui-primary);
  }

  .preset-installed-dot {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: var(--cui-secondary);
  }

  .preset-configure {
    display: grid;
    place-items: center;
    width: 30px;
    height: 32px;
    border-left: 1px solid var(--cui-glass-border);
    color: var(--cui-text-secondary);
    text-decoration: none;
  }

  .preset-configure:hover {
    color: var(--cui-primary);
    background: var(--cui-surface-1);
  }

  .preset-configure .material-icons {
    font-size: 0.9rem;
  }

  .inspect-form {
    display: flex;
    flex-direction: column;
    gap: 0.35rem;
  }

  .inspect-row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.45rem;
  }

  .url-input-wrap {
    flex: 1 1 260px;
    min-width: 0;
    display: flex;
    align-items: center;
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-control, 8px);
    background: var(--cui-input-bg);
    padding-right: 0.3rem;
  }

  .url-input-wrap input {
    flex: 1;
    min-width: 0;
    min-height: 38px;
    padding: 0.45rem 0.7rem;
    border: 0;
    background: transparent;
    color: var(--cui-text-primary);
    font: 400 0.78rem/1.3 var(--cui-font-mono);
  }

  .url-input-wrap input:focus-visible {
    outline: none;
  }

  .url-input-wrap:focus-within {
    border-color: var(--cui-primary);
    box-shadow: 0 0 0 2px color-mix(in srgb, var(--cui-primary) 35%, transparent);
  }

  .inline-url-tool {
    display: inline-flex;
    align-items: center;
    gap: 0.25rem;
    height: 28px;
    padding: 0 0.5rem;
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-sm, 6px);
    background: var(--cui-surface-2);
    color: var(--cui-text-secondary);
    font: 700 0.66rem/1 var(--cui-font-mono);
    cursor: pointer;
  }

  .inline-url-tool .material-icons {
    font-size: 0.9rem;
  }

  .preview-card {
    display: flex;
    flex-direction: column;
    gap: 0.75rem;
    padding: 0.85rem;
    border-radius: var(--cui-radius-control, 8px);
    border: 1px solid color-mix(in srgb, var(--cui-primary) 34%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-primary) 5%, var(--cui-surface-1));
  }

  .preview-head {
    display: flex;
    align-items: center;
    gap: 0.65rem;
  }

  .modal-copy {
    margin: 0;
    font-size: 0.78rem;
    line-height: 1.5;
    color: var(--cui-text-secondary);
  }

  .spec-grid {
    display: flex;
    flex-direction: column;
    gap: 0.45rem;
  }

  .spec-row {
    display: flex;
    align-items: flex-start;
    flex-wrap: wrap;
    gap: 0.5rem;
  }

  .spec-label {
    width: 112px;
    flex-shrink: 0;
    font: 700 0.66rem/1.6 var(--cui-font-mono);
    text-transform: uppercase;
    color: var(--cui-text-tertiary);
  }

  .spec-pills {
    flex: 1;
    display: flex;
    flex-wrap: wrap;
    gap: 0.3rem;
  }

  .preview-advisory {
    padding: 0.6rem 0.75rem;
    border-radius: var(--cui-radius-sm, 6px);
    border: 1px solid color-mix(in srgb, var(--cui-primary) 32%, var(--cui-glass-border));
    background: var(--cui-surface-2);
    font-size: 0.74rem;
    color: var(--cui-text-secondary);
    display: flex;
    flex-direction: column;
    gap: 0.4rem;
  }

  .preview-advisory.urgent {
    border-color: color-mix(in srgb, var(--cui-gold) 45%, var(--cui-glass-border));
    color: var(--cui-gold);
  }

  .preview-advisory p {
    margin: 0;
    line-height: 1.45;
  }

  .advisory-link,
  .external-config-link {
    display: inline-flex;
    align-items: center;
    gap: 0.3rem;
    height: 32px;
    padding: 0 0.7rem;
    border-radius: var(--cui-radius-control, 8px);
    border: 1px solid color-mix(in srgb, var(--cui-primary) 36%, var(--cui-glass-border));
    background: var(--cui-surface-0);
    color: var(--cui-primary);
    font: 700 0.72rem/1 var(--cui-font-mono);
    text-decoration: none;
    align-self: flex-start;
  }

  .advisory-link .material-icons,
  .external-config-link .material-icons {
    font-size: 0.9rem;
  }

  .detail-control-bar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 0.5rem;
    padding: 0.6rem 0.75rem;
    border-radius: var(--cui-radius-control, 8px);
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-surface-1);
  }

  .priority-controls {
    display: flex;
    align-items: center;
    gap: 0.35rem;
  }

  .modal-footer-split {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: var(--cui-space-xs);
    width: 100%;
  }

  .footer-right-group,
  .modal-footer-right {
    display: flex;
    align-items: center;
    justify-content: flex-end;
    flex-wrap: wrap;
    gap: var(--cui-space-xs);
  }

  .modal-footer-right {
    width: 100%;
  }
</style>
