<script lang="ts">
  import {
    ClipboardPaste,
    Download,
    ExternalLink,
    Network,
    Plus,
    Puzzle,
    RefreshCw,
    Search,
    SlidersHorizontal,
    Trash2,
    X,
  } from 'lucide-svelte';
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

  interface Props {
    embeddedInBanner?: boolean;
  }

  let { embeddedInBanner = false }: Props = $props();

  let showAddModal = $state(false);
  let inspectedAddonId = $state<string | null>(null);
  let pendingDelete = $state<StremioAddonView | null>(null);

  let quickUrl = $state('');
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
  const availableQuickPresets = $derived(
    STREMIO_PRESETS.filter((preset) => !isStremioPresetInstalled(preset, addons)),
  );

  function badgeToneForConfig(kind: string): 'success' | 'danger' | 'warning' | 'neutral' {
    if (kind === 'configured') return 'success';
    if (kind === 'required') return 'danger';
    if (kind === 'optional') return 'warning';
    return 'neutral';
  }

  function badgeToneForResource(tone: string): 'success' | 'accent' | 'neutral' {
    if (tone === 'stream') return 'success';
    if (tone === 'catalog' || tone === 'subtitles' || tone === 'meta') return 'accent';
    return 'neutral';
  }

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

  function openAddModal(prefillUrl = '') {
    installUrl = prefillUrl;
    preview = null;
    previewNormalizedUrl = '';
    previewLogoFailed = false;
    modalMessage = '';
    modalMessageIsError = false;
    showAddModal = true;
  }

  function handleQuickAddSubmit(event: SubmitEvent) {
    event.preventDefault();
    const candidate = quickUrl.trim();
    if (!candidate) {
      openAddModal();
      return;
    }
    const normalized = normalizeStremioInstallUrl(candidate) ?? candidate;
    quickUrl = '';
    openAddModal(normalized);
    void previewAddon(normalized);
  }

  function handleQuickPreset(preset: StremioPreset) {
    openAddModal(preset.url);
    void previewAddon(preset.url);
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

<section
  class="stremio-surface"
  class:embedded={embeddedInBanner}
  aria-labelledby="stremio-addons-title"
>
  {#if embeddedInBanner}
    <h2 id="stremio-addons-title" class="sr-only">Stremio stream &amp; catalog addons</h2>
  {:else}
    <div class="bento-head">
      <span class="head-logo" aria-hidden="true"><Puzzle size={20} /></span>
      <h2 id="stremio-addons-title">STREMIO ADDONS</h2>
      <span class="installed-count">{addons.length} INSTALLED</span>
      <button
        class="refresh-action"
        type="button"
        title="Refresh addon manifests"
        aria-label="Refresh addon manifests"
        disabled={refreshing || busy || addons.length === 0}
        onclick={refreshAll}
      >
        <span class:spinning={refreshing}><RefreshCw size={16} aria-hidden="true" /></span>
      </button>
    </div>

    <div class="card-banner">
      <div class="banner-dots" aria-hidden="true"></div>
      <div class="banner-logo-ring" aria-hidden="true">
        <Puzzle size={36} />
      </div>
    </div>
  {/if}

  <div class="bento-body">
    <div class="add-block">
      <form onsubmit={handleQuickAddSubmit}>
        <input
          id="stremio-quick-url"
          aria-label="Addon manifest URL"
          type="text"
          inputmode="url"
          spellcheck="false"
          bind:value={quickUrl}
          placeholder="https://addon.example.com/manifest.json"
          autocomplete="url"
          disabled={busy}
        />
        <Button
          class="primary-add"
          type="submit"
          size="sm"
          accent="var(--addon-accent)"
          title="Add Stremio addon"
          aria-label="Add Stremio addon"
          disabled={busy}
        >
          <Plus size={18} aria-hidden="true" />
        </Button>
      </form>
      <div class="quick-add">
        {#if availableQuickPresets.length > 0}
          <span>Quick add</span>
          {#each availableQuickPresets as preset (preset.name)}
            <button
              type="button"
              disabled={busy}
              title={`${preset.name} — ${preset.tagline}`}
              onclick={() => handleQuickPreset(preset)}
            >
              <Puzzle size={14} aria-hidden="true" />
              <span>{preset.name}</span>
            </button>
          {/each}
        {/if}
        <button
          type="button"
          class="quick-modal-trigger"
          disabled={busy}
          onclick={() => openAddModal()}
        >
          <Plus size={14} aria-hidden="true" />
          <span>Add Stremio addon</span>
        </button>
      </div>
    </div>

    <div class="block-divider"></div>

    {#if message}
      <p class="status-banner" class:error={messageIsError} role="status" aria-live="polite">
        {message}
      </p>
    {/if}

    <div class="list-header">
      <h3>YOUR ADDONS</h3>
      <div class="list-header-right">
        <span
          >{addons.length} installed · {addons.filter((addon) => addon.enabled).length} enabled</span
        >
        {#if embeddedInBanner}
          <button
            class="refresh-action compact"
            type="button"
            title="Refresh addon manifests"
            aria-label="Refresh addon manifests"
            disabled={refreshing || busy || addons.length === 0}
            onclick={refreshAll}
          >
            <span class:spinning={refreshing}><RefreshCw size={14} aria-hidden="true" /></span>
          </button>
        {/if}
      </div>
    </div>

    {#if addons.length}
      <ol class="addon-list" aria-label="Addon resolution priority">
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

          <li class="addon-card" class:disabled={!addon.enabled}>
            <div class="card-summary">
              <div class="addon-icon" aria-hidden="true">
                {#if addon.logo && !failedLogos.includes(addon.id)}
                  <img
                    src={addon.logo}
                    alt=""
                    referrerpolicy="no-referrer"
                    onerror={() => (failedLogos = [...failedLogos, addon.id])}
                  />
                {:else}
                  <Puzzle size={22} />
                {/if}
              </div>

              <div class="addon-row-name">
                <strong>{addon.name}</strong>
                <span class="priority-tag mono" title="Resolution priority">#{index + 1}</span>
              </div>

              <div class="addon-row-badges">
                <span class="addon-version mono">v{addon.version || '—'}</span>
                <span class="addon-sep" aria-hidden="true">-</span>
                {#if isSyncing}
                  <Badge tone="accent" size="xs" dot>Syncing…</Badge>
                {:else if health}
                  <Badge
                    tone={health.healthy ? 'success' : 'danger'}
                    size="xs"
                    mono
                    dot
                    title={health.message}
                  >
                    {health.healthy
                      ? health.latency_ms !== null
                        ? `${health.latency_ms}ms`
                        : 'Healthy'
                      : 'Offline'}
                  </Badge>
                {:else}
                  <Badge tone={addon.enabled ? 'neutral' : 'warning'} size="xs" mono>
                    {addon.enabled ? 'Ready' : 'Paused'}
                  </Badge>
                {/if}
                <Badge tone={badgeToneForConfig(configStatus.kind)} size="xs">
                  {configStatus.label}
                </Badge>
                {#each resourcePills as pill (pill.key)}
                  {@const rTone = badgeToneForResource(pill.tone)}
                  <Badge tone={rTone} size="xs">
                    {pill.label}
                  </Badge>
                {/each}
              </div>

              <p
                class="addon-row-desc"
                title={addon.description ||
                  addon.transportHost ||
                  addon.manifestId ||
                  'No description provided.'}
              >
                {addon.description ||
                  addon.transportHost ||
                  addon.manifestId ||
                  'No description provided.'}
              </p>
            </div>

            <div class="card-divider"></div>

            <div class="card-controls">
              <label class="addon-toggle">
                <input
                  type="checkbox"
                  checked={addon.enabled}
                  disabled={rowBusyId !== null}
                  aria-label={`Toggle ${addon.name}`}
                  onchange={() => toggleAddon(addon)}
                />
                <span aria-hidden="true"></span>
                <b>{addon.enabled ? 'Enabled' : 'Disabled'}</b>
              </label>

              <div class="row-actions">
                <button
                  type="button"
                  class="icon-action"
                  title="Move up in resolution priority"
                  aria-label={`Move ${addon.name} up`}
                  disabled={index === 0 || rowBusyId !== null}
                  onclick={() => moveAddon(addon, -1)}
                >
                  ↑
                </button>
                <button
                  type="button"
                  class="icon-action"
                  title="Move down in resolution priority"
                  aria-label={`Move ${addon.name} down`}
                  disabled={index === addons.length - 1 || rowBusyId !== null}
                  onclick={() => moveAddon(addon, 1)}
                >
                  ↓
                </button>
                <button
                  type="button"
                  class="icon-action"
                  title={`Details & options for ${addon.name}`}
                  aria-label={`Configure ${addon.name}`}
                  onclick={() => {
                    detailMessage = '';
                    detailMessageIsError = false;
                    inspectedAddonId = addon.id;
                  }}
                >
                  <SlidersHorizontal size={16} aria-hidden="true" />
                </button>
                <button
                  type="button"
                  class="icon-action danger"
                  title={`Delete ${addon.name}`}
                  aria-label={`Delete ${addon.name}`}
                  disabled={rowBusyId !== null}
                  onclick={() => {
                    deleteError = '';
                    pendingDelete = addon;
                  }}
                >
                  <Trash2 size={16} aria-hidden="true" />
                </button>
              </div>
            </div>
          </li>
        {/each}
      </ol>
    {:else}
      <p class="empty-state">No addons installed. Add a manifest URL or choose a preset.</p>
    {/if}
  </div>
</section>

<!-- Modal 1: Add & Inspect Stremio Addon -->
<Modal
  open={showAddModal}
  onClose={() => {
    if (!busy) showAddModal = false;
  }}
  maxWidth="640px"
  accent="#9966CC"
  ariaLabel="Add Stremio addon"
>
  {#snippet header()}
    <div class="modal-heading">
      <span class="modal-lead-icon"><Puzzle size={18} aria-hidden="true" /></span>
      <div>
        <h3>Add Stremio addon</h3>
        <p class="modal-sub">
          Pick a curated Debrid-ready preset or paste any <code>https://</code> /
          <code>stremio://</code> manifest URL to inspect before installing.
        </p>
      </div>
    </div>
    <button
      class="close-btn"
      type="button"
      aria-label="Close Add Stremio addon dialog"
      disabled={busy}
      onclick={() => {
        showAddModal = false;
      }}
    >
      <X size={18} aria-hidden="true" />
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
              <ExternalLink size={16} aria-hidden="true" />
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
              <X size={18} aria-hidden="true" />
            </button>
          {:else}
            <button
              type="button"
              class="inline-url-tool paste-btn"
              aria-label="Paste manifest URL from clipboard"
              disabled={busy}
              onclick={pasteFromClipboard}
            >
              <ClipboardPaste size={16} aria-hidden="true" />
              <span>Paste</span>
            </button>
          {/if}
        </div>
        <Button
          type="submit"
          size="sm"
          variant="secondary"
          loading={busy && !preview}
          disabled={busy || !installUrl.trim()}
          ><Search size={16} aria-hidden="true" />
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
                <ExternalLink size={16} aria-hidden="true" />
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
        loading={busy && Boolean(preview)}
        disabled={busy || !preview || !previewNormalizedUrl}
        onclick={installAddon}
        ><Download size={16} aria-hidden="true" />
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
    accent="#9966CC"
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
        <X size={18} aria-hidden="true" />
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
          disabled={rowBusyId !== null}
          onclick={() => {
            deleteError = '';
            pendingDelete = addon;
            inspectedAddonId = null;
          }}
          ><Trash2 size={16} aria-hidden="true" />
          Delete
        </Button>

        <div class="footer-right-group">
          <Button
            variant="secondary"
            size="sm"
            loading={isSyncing}
            disabled={rowBusyId !== null || isSyncing}
            onclick={() => testSingleAddon(addon)}
            ><Network size={16} aria-hidden="true" />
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
              <ExternalLink size={16} aria-hidden="true" />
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
        <span class="modal-lead-icon"><Trash2 size={18} aria-hidden="true" /></span>
        <h3>Delete {addon.name}?</h3>
      </div>
      <button
        class="close-btn"
        type="button"
        aria-label="Close delete confirmation"
        disabled={busy}
        onclick={() => (pendingDelete = null)}
      >
        <X size={18} aria-hidden="true" />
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
        <Button variant="danger" size="sm" loading={busy} onclick={deleteAddon}
          ><Trash2 size={16} aria-hidden="true" />
          Delete Addon
        </Button>
      </div>
    {/snippet}
  </Modal>
{/if}

<style>
  .stremio-surface {
    --addon-accent: #9966cc;
    display: flex;
    width: 100%;
    height: 100%;
    flex: 1 1 0;
    min-width: 0;
    min-height: 0;
    box-sizing: border-box;
    flex-direction: column;
    overflow: hidden;
    clip-path: var(--cui-chamfer-sm);
    border: 1px solid color-mix(in srgb, var(--addon-accent) 28%, var(--cui-line));
    background: color-mix(in srgb, var(--cui-surface-1) 88%, transparent);
  }

  .stremio-surface.embedded {
    border: 0;
    clip-path: none;
    background: transparent;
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

  .refresh-action.compact {
    width: 28px;
    height: 28px;
  }

  .list-header-right {
    display: inline-flex;
    align-items: center;
    gap: 0.5rem;
  }

  .bento-head,
  .card-banner,
  .quick-add,
  .list-header,
  .card-summary,
  .card-controls,
  .addon-toggle,
  .row-actions {
    display: flex;
    align-items: center;
  }

  .bento-head {
    position: relative;
    flex: none;
    gap: 0.55rem;
    overflow: hidden;
    padding: 0.65rem 0.9rem;
    border-left: 3px solid var(--addon-accent);
    font-family: var(--cui-font-mono);
  }

  .bento-head::after,
  .banner-dots {
    content: '';
    position: absolute;
    inset: 0;
    background-image: radial-gradient(rgba(0, 0, 0, 0.28) 1px, transparent 1px);
    background-size: 6px 6px;
    pointer-events: none;
  }

  .bento-head::after {
    mask-image: linear-gradient(to right, #000, transparent 70%);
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
    letter-spacing: 0.12em;
  }

  .head-logo {
    display: grid;
    place-items: center;
    color: var(--addon-accent);
    filter: drop-shadow(0 0 8px color-mix(in srgb, var(--addon-accent) 65%, transparent));
  }

  .installed-count {
    color: color-mix(in srgb, var(--addon-accent) 82%, var(--cui-text-secondary));
    font: 800 0.65rem/1 var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    letter-spacing: 0.08em;
  }

  .refresh-action {
    display: grid;
    width: 34px;
    height: 34px;
    place-items: center;
    flex: none;
    padding: 0;
    border: 1px solid color-mix(in srgb, var(--addon-accent) 45%, var(--cui-line));
    clip-path: var(--cui-chamfer-xs);
    background: color-mix(in srgb, var(--addon-accent) 10%, var(--cui-surface-2));
    color: var(--addon-accent);
    cursor: pointer;
    transition:
      border-color var(--cui-duration-fast) var(--cui-ease-out),
      background-color var(--cui-duration-fast) var(--cui-ease-out);
  }

  .refresh-action:hover:not(:disabled) {
    border-color: var(--addon-accent);
    background: color-mix(in srgb, var(--addon-accent) 18%, var(--cui-surface-2));
  }

  .refresh-action:focus-visible,
  .quick-add button:focus-visible,
  .icon-action:focus-visible,
  .preset-pick:focus-visible,
  .preset-configure:focus-visible {
    outline: 2px solid var(--addon-accent);
    outline-offset: 2px;
  }

  .refresh-action:disabled {
    opacity: 0.4;
    cursor: not-allowed;
  }

  .spinning {
    display: inline-flex;
    animation: stremio-spin 0.8s linear infinite;
  }

  @keyframes stremio-spin {
    to {
      transform: rotate(360deg);
    }
  }

  .card-banner {
    position: relative;
    justify-content: center;
    height: 68px;
    flex: none;
    overflow: hidden;
    background: linear-gradient(
      135deg,
      color-mix(in srgb, var(--addon-accent) 18%, transparent),
      color-mix(in srgb, var(--addon-accent) 7%, transparent) 52%,
      color-mix(in srgb, var(--cui-surface-0) 65%, transparent)
    );
  }

  .banner-logo-ring {
    position: relative;
    z-index: 1;
    display: grid;
    width: 48px;
    height: 48px;
    place-items: center;
    color: var(--addon-accent);
    filter: drop-shadow(0 0 12px color-mix(in srgb, var(--addon-accent) 72%, transparent));
  }

  .bento-body {
    display: flex;
    min-width: 0;
    min-height: 0;
    flex: 1 1 0;
    flex-direction: column;
    overflow: hidden;
    padding: 14px 16px 12px;
  }

  .stremio-surface.embedded .bento-body {
    padding: 0;
  }

  .add-block {
    flex: none;
  }

  .add-block form {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto;
    gap: 0.5rem;
  }

  .add-block input {
    min-width: 0;
    min-height: 40px;
    padding: 0.5rem 0.8rem;
    border: 1px solid color-mix(in srgb, var(--addon-accent) 28%, var(--cui-line));
    border-radius: 0;
    clip-path: var(--cui-chamfer-xs);
    background: var(--cui-input-bg);
    color: var(--cui-text-primary);
    font: 400 var(--cui-text-sm)/1.3 var(--cui-font-mono);
  }

  .add-block input:focus-visible {
    outline: 2px solid var(--addon-accent);
    outline-offset: 1px;
  }

  :global(.primary-add.flasharr-btn) {
    display: grid;
    width: 40px;
    min-width: 40px;
    height: 40px;
    min-height: 40px;
    place-items: center;
    padding: 0;
  }

  .quick-add {
    gap: 0.45rem;
    margin-top: 0.65rem;
    flex-wrap: wrap;
  }

  .quick-add > span {
    margin-right: 0.2rem;
    color: var(--cui-text-secondary);
    font-size: var(--cui-text-xs);
  }

  .quick-add button {
    display: inline-flex;
    align-items: center;
    gap: 0.35rem;
    min-height: 32px;
    padding: 0.3rem 0.65rem;
    border: 1px solid color-mix(in srgb, var(--addon-accent) 26%, var(--cui-line));
    border-radius: 0;
    clip-path: var(--cui-chamfer-xs);
    background: color-mix(in srgb, var(--cui-surface-2) 86%, transparent);
    color: var(--cui-text-secondary);
    font-size: var(--cui-text-xs);
    cursor: pointer;
  }

  .quick-add button:hover:not(:disabled) {
    border-color: color-mix(in srgb, var(--addon-accent) 62%, var(--cui-line));
    background: color-mix(in srgb, var(--addon-accent) 12%, var(--cui-surface-2));
    color: var(--cui-text-primary);
  }

  .quick-add .quick-modal-trigger {
    margin-inline-start: auto;
    color: var(--addon-accent);
    border-color: color-mix(in srgb, var(--addon-accent) 44%, var(--cui-line));
  }

  .preset-dot {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: var(--addon-accent);
  }

  .block-divider {
    height: 1px;
    flex: none;
    margin: 12px 0;
    background: color-mix(in srgb, var(--addon-accent) 20%, var(--cui-line));
  }

  .list-header {
    justify-content: space-between;
    gap: 1rem;
    flex: none;
    margin-bottom: 10px;
  }

  .list-header h3 {
    margin: 0;
    color: var(--cui-text-secondary);
    font: 800 var(--cui-text-xs)/1 var(--cui-font-mono);
    letter-spacing: 0.08em;
  }

  .list-header span {
    color: var(--cui-text-secondary);
    font-size: var(--cui-text-xs);
  }

  .empty-state {
    margin: 0;
    padding: 1.5rem 0;
    color: var(--cui-text-secondary);
    font-size: var(--cui-text-sm);
  }

  .addon-list {
    display: flex;
    flex-direction: column;
    width: 100%;
    min-width: 0;
    min-height: 0;
    flex: 1 1 0;
    gap: 0.55rem;
    padding: 0 6px 8px 0;
    margin: 0;
    overflow-x: hidden;
    overflow-y: auto;
    overscroll-behavior-y: contain;
    list-style: none;
    scrollbar-gutter: stable;
  }

  .addon-card {
    position: relative;
    flex: none;
    display: flex;
    flex-direction: column;
    gap: 8px;
    min-width: 0;
    padding: 11px 14px;
    border: 1px solid color-mix(in srgb, var(--addon-accent) 26%, var(--cui-line));
    clip-path: var(--cui-chamfer-xs);
    background: linear-gradient(
      135deg,
      color-mix(in srgb, var(--addon-accent) 9%, var(--cui-surface-2)),
      var(--cui-surface-2) 50%,
      color-mix(in srgb, var(--cui-primary) 4%, var(--cui-surface-2))
    );
    box-shadow: inset 3px 0 color-mix(in srgb, var(--addon-accent) 62%, transparent);
    transition:
      opacity 0.18s var(--cui-ease-standard),
      border-color 0.18s var(--cui-ease-standard);
  }

  .addon-card:hover {
    border-color: color-mix(in srgb, var(--addon-accent) 52%, var(--cui-line));
  }

  .addon-card.disabled {
    opacity: 0.62;
  }

  .card-summary {
    display: grid;
    grid-template-columns: 40px minmax(0, 1fr);
    grid-template-rows: auto auto auto;
    column-gap: 0.75rem;
    row-gap: 0.28rem;
    align-items: center;
    min-width: 0;
  }

  .addon-icon {
    grid-column: 1;
    grid-row: 1 / 3;
    display: grid;
    width: 40px;
    height: 40px;
    place-items: center;
    overflow: hidden;
    border-radius: 50%;
    border: 1px solid color-mix(in srgb, var(--addon-accent) 32%, var(--cui-line));
    background: var(--cui-surface-1);
    color: var(--addon-accent);
  }

  .addon-icon img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }

  .addon-row-name {
    grid-column: 2;
    grid-row: 1;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 0.5rem;
    min-width: 0;
  }

  .addon-row-name strong {
    min-width: 0;
    overflow: hidden;
    color: var(--cui-text-primary);
    font-family: var(--cui-font-heading);
    font-size: var(--cui-text-sm);
    font-weight: 700;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .priority-tag {
    flex: none;
    color: var(--addon-accent);
    font-size: var(--cui-text-xs);
    font-weight: 700;
    font-variant-numeric: tabular-nums;
  }

  .addon-row-badges {
    grid-column: 2;
    grid-row: 2;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.35rem;
    min-width: 0;
  }

  .addon-version {
    color: var(--cui-text-secondary);
    font-size: var(--cui-text-xs);
    font-weight: 600;
    font-variant-numeric: tabular-nums;
  }

  .addon-sep {
    color: var(--cui-text-tertiary);
    font-size: var(--cui-text-xs);
  }

  .addon-row-desc {
    grid-column: 1 / -1;
    grid-row: 3;
    margin: 0.1rem 0 0;
    color: var(--cui-text-secondary);
    font-size: var(--cui-text-xs);
    line-height: 1.4;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .card-divider {
    height: 1px;
    background: color-mix(in srgb, var(--addon-accent) 24%, var(--cui-line));
  }

  .card-controls {
    justify-content: space-between;
    gap: 0.75rem;
  }

  .addon-toggle {
    gap: 0.55rem;
    min-height: 32px;
    cursor: pointer;
  }

  .addon-toggle input {
    position: absolute;
    opacity: 0;
    pointer-events: none;
  }

  .addon-toggle > span {
    position: relative;
    width: 34px;
    height: 20px;
    border: 1px solid color-mix(in srgb, var(--addon-accent) 42%, var(--cui-line));
    border-radius: 2px;
    background: var(--cui-surface-0);
  }

  .addon-toggle > span::after {
    content: '';
    position: absolute;
    top: 3px;
    left: 3px;
    width: 12px;
    height: 12px;
    border: 1px solid var(--cui-line-strong);
    border-radius: 1px;
    background: var(--cui-surface-3);
    transition:
      transform 0.14s var(--cui-ease-standard),
      background 0.14s var(--cui-ease-standard),
      box-shadow 0.14s var(--cui-ease-standard);
  }

  .addon-toggle input:checked + span {
    border-color: var(--addon-accent);
    background: color-mix(in srgb, var(--addon-accent) 18%, var(--cui-surface-0));
    box-shadow:
      inset 0 0 8px color-mix(in srgb, var(--addon-accent) 24%, transparent),
      0 0 10px color-mix(in srgb, var(--addon-accent) 16%, transparent);
  }

  .addon-toggle input:checked + span::after {
    transform: translateX(14px);
    border-color: var(--addon-accent);
    background: var(--addon-accent);
    box-shadow: 0 0 8px color-mix(in srgb, var(--addon-accent) 75%, transparent);
  }

  .addon-toggle input:focus-visible + span {
    outline: 2px solid var(--addon-accent);
    outline-offset: 2px;
  }

  .addon-toggle b {
    color: var(--cui-text-secondary);
    font: 800 0.7rem/1 var(--cui-font-mono);
    letter-spacing: 0.04em;
  }

  .addon-toggle input:checked ~ b {
    color: var(--addon-accent);
  }

  .row-actions {
    gap: 0.2rem;
  }

  .icon-action {
    display: grid;
    place-items: center;
    width: 32px;
    height: 32px;
    padding: 0;
    border: 1px solid transparent;
    border-radius: var(--cui-radius-sm);
    background: transparent;
    color: var(--cui-text-secondary);
    font: 700 var(--cui-text-sm)/1 var(--cui-font-mono);
    cursor: pointer;
  }

  .icon-action:hover:not(:disabled) {
    border-color: color-mix(in srgb, var(--addon-accent) 36%, var(--cui-line));
    background: var(--cui-surface-hover);
    color: var(--cui-text-primary);
  }

  .icon-action.danger {
    color: var(--cui-danger);
  }

  .icon-action:disabled {
    opacity: 0.3;
    cursor: not-allowed;
  }

  .status-banner {
    margin: 0 0 10px;
    padding: 0.5rem 0.75rem;
    border-radius: var(--cui-radius-control);
    border: 1px solid color-mix(in srgb, var(--cui-secondary) 36%, var(--cui-line));
    background: color-mix(in srgb, var(--cui-secondary) 9%, var(--cui-surface-1));
    color: var(--cui-secondary);
    font-size: var(--cui-text-xs);
  }

  .status-banner.error {
    border-color: color-mix(in srgb, var(--cui-danger) 42%, var(--cui-line));
    background: color-mix(in srgb, var(--cui-danger) 10%, var(--cui-surface-1));
    color: var(--cui-danger);
  }

  .addon-monogram {
    font: 800 var(--cui-text-xs)/1 var(--cui-font-mono);
    color: var(--addon-accent);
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
    font-size: var(--cui-text-sm);
    font-weight: 700;
    color: var(--cui-text-primary);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .priority-pill {
    padding: 1px 6px;
    border-radius: var(--cui-radius-full);
    border: 1px solid color-mix(in srgb, var(--addon-accent) 42%, var(--cui-line));
    background: color-mix(in srgb, var(--addon-accent) 12%, var(--cui-surface-0));
    color: var(--addon-accent);
    font: 700 var(--cui-text-xs)/1.3 var(--cui-font-mono);
  }

  .tile-host {
    font-size: var(--cui-text-xs);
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
    border: 1px solid var(--cui-line);
    background: var(--cui-surface-1);
    font: 700 var(--cui-text-xs)/1.3 var(--cui-font-mono);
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
    border-color: color-mix(in srgb, var(--cui-secondary) 38%, var(--cui-line));
    color: var(--cui-secondary);
  }

  .health-pill.bad {
    border-color: color-mix(in srgb, var(--cui-danger) 42%, var(--cui-line));
    color: var(--cui-danger);
  }

  .health-pill.syncing {
    color: var(--addon-accent);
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
    border: 1px solid var(--cui-line);
    background: var(--cui-surface-1);
    color: var(--cui-text-secondary);
    font: 700 var(--cui-text-xs)/1.3 var(--cui-font-mono);
  }

  .cap-pill.config-configured,
  .cap-pill.tone-stream {
    border-color: color-mix(in srgb, var(--cui-secondary) 36%, var(--cui-line));
    background: color-mix(in srgb, var(--cui-secondary) 10%, var(--cui-surface-0));
    color: var(--cui-secondary);
  }

  .cap-pill.config-required {
    border-color: color-mix(in srgb, var(--cui-danger) 42%, var(--cui-line));
    background: color-mix(in srgb, var(--cui-danger) 10%, var(--cui-surface-0));
    color: var(--cui-danger);
  }

  .cap-pill.config-optional {
    border-color: color-mix(in srgb, var(--cui-gold) 42%, var(--cui-line));
    background: color-mix(in srgb, var(--cui-gold) 10%, var(--cui-surface-0));
    color: var(--cui-gold);
  }

  .cap-pill.tone-catalog,
  .cap-pill.tone-subtitles {
    border-color: color-mix(in srgb, var(--addon-accent) 40%, var(--cui-line));
    color: var(--addon-accent);
  }

  .quick-toggle {
    display: inline-flex;
    align-items: center;
    gap: 0.4rem;
    font: 700 var(--cui-text-xs)/1.2 var(--cui-font-mono);
    color: var(--cui-text-secondary);
    cursor: pointer;
    user-select: none;
  }

  .quick-toggle input {
    accent-color: var(--addon-accent);
    cursor: pointer;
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
    color: #9966cc;
    font-size: var(--cui-text-xl);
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
    font: 700 var(--cui-text-xs)/1.2 var(--cui-font-mono);
    color: var(--cui-text-secondary);
  }

  .presets-box {
    display: flex;
    flex-direction: column;
    gap: 0.55rem;
    padding: 0.75rem;
    border-radius: var(--cui-radius-control);
    border: 1px solid var(--cui-line);
    background: var(--cui-surface-1);
  }

  .presets-header {
    display: flex;
    flex-direction: column;
    gap: 3px;
  }

  .presets-hint {
    font-size: var(--cui-text-xs);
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
    border-radius: var(--cui-radius-control);
    border: 1px solid var(--cui-line);
    background: var(--cui-surface-2);
    overflow: hidden;
  }

  .preset-chip.installed {
    border-color: color-mix(in srgb, #9966cc 42%, var(--cui-line));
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
    font: 700 var(--cui-text-xs)/1 var(--cui-font-body);
    cursor: pointer;
  }

  .preset-pick:hover:not(:disabled) {
    color: #9966cc;
  }

  .preset-monogram {
    font: 800 var(--cui-text-xs)/1 var(--cui-font-mono);
    color: #9966cc;
  }

  .preset-installed-dot {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: #9966cc;
  }

  .preset-configure {
    display: grid;
    place-items: center;
    width: 30px;
    height: 32px;
    border-left: 1px solid var(--cui-line);
    color: var(--cui-text-secondary);
    text-decoration: none;
  }

  .preset-configure:hover {
    color: #9966cc;
    background: var(--cui-surface-1);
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
    border: 1px solid var(--cui-input-border);
    border-radius: var(--cui-radius-control);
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
    font: 400 var(--cui-text-sm)/1.3 var(--cui-font-mono);
  }

  .url-input-wrap:focus-within {
    border-color: #9966cc;
    box-shadow: 0 0 0 2px color-mix(in srgb, #9966cc 32%, transparent);
  }

  .inline-url-tool {
    display: inline-flex;
    align-items: center;
    gap: 0.25rem;
    height: 28px;
    padding: 0 0.5rem;
    border: 1px solid var(--cui-line);
    border-radius: var(--cui-radius-sm);
    background: var(--cui-surface-2);
    color: var(--cui-text-secondary);
    font: 700 var(--cui-text-xs)/1 var(--cui-font-mono);
    cursor: pointer;
  }

  .preview-card {
    display: flex;
    flex-direction: column;
    gap: 0.75rem;
    padding: 0.85rem;
    border-radius: var(--cui-radius-control);
    border: 1px solid color-mix(in srgb, #9966cc 32%, var(--cui-line));
    background: color-mix(in srgb, #9966cc 6%, var(--cui-surface-1));
  }

  .preview-head {
    display: flex;
    align-items: center;
    gap: 0.65rem;
  }

  .modal-copy {
    margin: 0;
    font-size: var(--cui-text-sm);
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
    font: 700 var(--cui-text-xs)/1.6 var(--cui-font-mono);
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
    border-radius: var(--cui-radius-sm);
    border: 1px solid color-mix(in srgb, #9966cc 28%, var(--cui-line));
    background: var(--cui-surface-2);
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
    display: flex;
    flex-direction: column;
    gap: 0.4rem;
  }

  .preview-advisory.urgent {
    border-color: color-mix(in srgb, var(--cui-gold) 45%, var(--cui-line));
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
    border-radius: var(--cui-radius-control);
    border: 1px solid color-mix(in srgb, #9966cc 34%, var(--cui-line));
    background: var(--cui-surface-0);
    color: #9966cc;
    font: 700 var(--cui-text-xs)/1 var(--cui-font-mono);
    text-decoration: none;
    align-self: flex-start;
  }

  .detail-control-bar {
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

  @media (max-width: 900px) {
    .stremio-surface {
      height: auto;
      overflow: visible;
    }
    .addon-list {
      height: auto;
      overflow: visible;
    }
    .quick-add .quick-modal-trigger {
      margin-inline-start: 0;
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .spinning {
      animation: none;
    }
    .addon-card,
    .addon-toggle > span::after {
      transition: none;
    }
  }
</style>
