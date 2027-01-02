<!-- Lucian UX/UI Prompt #389 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#389 -->
<script lang="ts">
  import {
    ArrowRight,
    AudioLines,
    BellRing,
    Captions,
    Server,
    SlidersHorizontal,
    Trash2,
    X,
  } from 'lucide-svelte';
  import { onMount } from 'svelte';
  import { resolve } from '$app/paths';
  import { Button, Modal } from '@media-set/core-ui';
  import ExpandingPanels, {
    type ExpandingPanelItem,
  } from '$lib/components/ui/ExpandingPanels.svelte';
  import { messageOf } from '$lib/api/fieldErrors';
  import type { PluginDto } from '$lib/api/generated/PluginDto';
  import type { PluginInstanceDto } from '$lib/api/generated/PluginInstanceDto';
  import AlertChannelsPanel from '$lib/components/settings/AlertChannelsPanel.svelte';
  import CalendarFeedCard from '$lib/components/settings/CalendarFeedCard.svelte';
  import DubbingSettingsCard from '$lib/components/settings/DubbingSettingsCard.svelte';
  import IntegrationCards, {
    type RecentHealthCheck,
  } from '$lib/components/settings/IntegrationCards.svelte';
  import PluginInstanceForm from '$lib/components/settings/PluginInstanceForm.svelte';
  import type { LibraryOverview } from '$lib/stores/arr';
  import { pluginsStore } from '$lib/stores/plugins.svelte';
  import type { IntegrationStatusState } from '$lib/stores/system';
  import { toasts } from '$lib/stores/toasts';

  interface Props {
    apiKeySet?: boolean | null;
    integrationStatusValue?: IntegrationStatusState;
    libraryOverview?: LibraryOverview | null;
    indexerApiKey?: string;
    requestedPanelId?: string | null;
  }

  let {
    apiKeySet = null,
    integrationStatusValue = undefined,
    libraryOverview = null,
    indexerApiKey = $bindable(''),
    requestedPanelId = null,
  }: Props = $props();

  function retainLegacyPropCompat() {
    return [integrationStatusValue, indexerApiKey];
  }
  void retainLegacyPropCompat;

  const MEDIA_SLUGS = new Set(['jellyfin', 'emby', 'qbittorrent']);
  const ALERT_SLUGS = new Set(['discord', 'telegram', 'ntfy', 'webhook']);
  const SUBTITLE_SLUGS = new Set(['opensubtitles', 'subdl', 'podnapisi', 'bazarr']);

  const mediaInstanceCount = $derived(
    pluginsStore.instances.filter((i) => MEDIA_SLUGS.has(i.plugin)).length,
  );
  const alertInstanceCount = $derived(
    pluginsStore.instances.filter((i) => ALERT_SLUGS.has(i.plugin)).length,
  );
  const subtitleActiveCount = $derived(
    pluginsStore.instances.filter((i) => SUBTITLE_SLUGS.has(i.plugin) && i.enabled).length,
  );

  const integrationPanels = $derived<ExpandingPanelItem[]>([
    {
      id: 'dubbing',
      title: 'Dubarr V2 · Dubbing',
      summary: 'Connect your Vietnamese AI dubbing service, encrypted API key, and auto-dub hooks.',
      statusText: 'Dubbing',
      accent: '#9966CC',
      bg: 'radial-gradient(70% 60% at 15% 0%, color-mix(in srgb, #9966CC 8%, transparent), transparent 70%)',
    },
    {
      id: 'media',
      title: 'Media Servers & Arr',
      summary:
        'Embedded Radarr-lite/Sonarr-lite status plus Jellyfin & Emby library refresh hooks.',
      statusText: `${mediaInstanceCount} configured`,
      accent: 'var(--cui-primary)',
      bg: 'radial-gradient(70% 60% at 15% 0%, color-mix(in srgb, var(--cui-primary) 8%, transparent), transparent 70%)',
    },
    {
      id: 'alerts',
      title: 'Alerts & Calendar',
      summary: 'Outbound Discord, Telegram, ntfy, webhook alerts and read-only iCal feed (.ics).',
      statusText: `${alertInstanceCount} alerts`,
      accent: 'var(--cui-gold)',
      bg: 'radial-gradient(70% 60% at 15% 0%, color-mix(in srgb, var(--cui-gold) 7%, transparent), transparent 70%)',
    },
    {
      id: 'subtitles',
      title: 'Subtitles · Bazarr-lite',
      summary: 'Manage OpenSubtitles, SubDL, Podnapisi, Bazarr, and extra registered plugins.',
      statusText: `${subtitleActiveCount} active`,
      accent: 'var(--cui-secondary)',
      bg: 'radial-gradient(70% 60% at 15% 0%, color-mix(in srgb, var(--cui-secondary) 7%, transparent), transparent 70%)',
    },
  ]);

  let loading = $state(false);
  let refreshing = $state(false);
  let loadError = $state('');

  let testingInstanceIds = $state<Record<string, boolean>>({});
  let togglingIds = $state<Record<string, boolean>>({});

  let recentChecks = $state<Record<string, RecentHealthCheck>>({});

  let modalTarget = $state<{ plugin: PluginDto; instance?: PluginInstanceDto } | null>(null);
  let deleteTarget = $state<PluginInstanceDto | null>(null);
  let deleting = $state(false);
  let deleteError = $state('');

  async function reloadPlugins(initial = false) {
    if (initial) loading = true;
    else refreshing = true;
    loadError = '';
    try {
      await pluginsStore.load();
    } catch (err) {
      loadError = messageOf(err, 'Could not fetch plugin descriptors and instances.');
    } finally {
      loading = false;
      refreshing = false;
    }
  }

  onMount(() => {
    pluginsStore.start();
    void reloadPlugins(!pluginsStore.loaded);
  });

  function handleOpenAdd(slug: string) {
    const descriptor = pluginsStore.pluginOf(slug);
    if (!descriptor) {
      toasts.error(`Plugin "${slug}" is not available in this build.`);
      return;
    }
    modalTarget = { plugin: descriptor };
  }

  function handleOpenEdit(instance: PluginInstanceDto) {
    const descriptor = pluginsStore.pluginOf(instance.plugin);
    if (!descriptor) {
      toasts.error(`Schema for "${instance.plugin}" could not be found.`);
      return;
    }
    modalTarget = { plugin: descriptor, instance };
  }

  async function handleFormDone() {
    const savedLabel = modalTarget?.instance
      ? `${modalTarget.instance.name} updated.`
      : `${modalTarget?.plugin.name ?? 'Integration'} added.`;
    modalTarget = null;
    await pluginsStore.load().catch(() => {});
    toasts.success(savedLabel);
  }

  async function handleTestInstance(instance: PluginInstanceDto) {
    testingInstanceIds = { ...testingInstanceIds, [instance.id]: true };
    try {
      const result = await pluginsStore.test(instance.id);
      recentChecks = {
        ...recentChecks,
        [instance.id]: { check: result, checkedAt: Date.now() },
      };
      if (result.healthy) {
        toasts.success(`${instance.name}: ${result.message}`);
      } else {
        toasts.error(`${instance.name}: ${result.message}`);
      }
    } catch (err) {
      const msg = messageOf(err, 'Connection test could not complete.');
      recentChecks = {
        ...recentChecks,
        [instance.id]: {
          check: { healthy: false, message: msg, latency_ms: null },
          checkedAt: Date.now(),
        },
      };
      toasts.error(`${instance.name}: ${msg}`);
    } finally {
      testingInstanceIds = { ...testingInstanceIds, [instance.id]: false };
    }
  }

  async function handleToggleEnabled(instance: PluginInstanceDto) {
    togglingIds = { ...togglingIds, [instance.id]: true };
    const nextEnabled = !instance.enabled;
    try {
      await pluginsStore.update(instance.id, {
        name: instance.name,
        enabled: nextEnabled,
        settings: instance.settings,
        secrets: {},
      });
      toasts.success(`${instance.name} ${nextEnabled ? 'enabled' : 'disabled'}.`);
    } catch (err) {
      toasts.error(messageOf(err, `Could not update ${instance.name}.`));
    } finally {
      togglingIds = { ...togglingIds, [instance.id]: false };
    }
  }

  async function confirmDelete() {
    if (!deleteTarget) return;
    const target = deleteTarget;
    deleting = true;
    deleteError = '';
    try {
      await pluginsStore.remove(target.id);
      const restChecks = { ...recentChecks };
      delete restChecks[target.id];
      recentChecks = restChecks;
      deleteTarget = null;
      toasts.success(`${target.name} removed.`);
    } catch (err) {
      deleteError = messageOf(err, `Could not delete ${target.name}.`);
      toasts.error(deleteError);
    } finally {
      deleting = false;
    }
  }

  function modalHintFor(slug: string): string {
    switch (slug) {
      case 'discord':
        return 'Create a Webhook in Discord Channel Settings -> Integrations -> Webhooks, then paste the Webhook URL below.';
      case 'telegram':
        return 'Create a bot via @BotFather for your Bot Token, then enter your numeric Chat ID or @channelhandle.';
      case 'ntfy':
        return 'Enter https://ntfy.sh (or your self-hosted ntfy server) and the topic name subscribed in your ntfy mobile app.';
      case 'webhook':
        return 'Sends structured JSON event POSTs to Home Assistant, Gotify, Apprise, n8n, or your custom endpoint.';
      case 'jellyfin':
      case 'emby':
        return 'Set path_from and path_to when Flasharr and your media server mount the library at different container paths.';
      case 'qbittorrent':
        return 'Enter your qBittorrent WebUI URL (e.g. http://127.0.0.1:8080 when sharing Gluetun). Authenticate with an API key (recommended for qBittorrent v5+, sent as Bearer token) or Username & Password — API key takes precedence when both are set. Leave all blank only if LocalHostAuth bypass is enabled.';
      case 'torznab':
      case 'rss':
        return 'Supports Torznab, Newznab, and plain RSS feed formats with automatic polite request pacing.';
      case 'opensubtitles':
      case 'subdl':
      case 'podnapisi':
        return 'Used by the embedded Bazarr-lite pipeline for Vietnamese (VI) and English (EN) subtitle sidecars.';
      case 'bazarr':
        return 'Enter your Bazarr server address (port 6767 by default) and the API key from Bazarr -> Settings -> General -> Security.';
      case 'http_host':
        return 'Leave fields blank for direct HTTP/HTTPS downloads, or configure a debrid /unrestrict/link endpoint and auth headers.';
      default:
        return 'Changes apply live without restarting Flasharr.';
    }
  }
</script>

<div class="integrations-expanding-wrap">
  <ExpandingPanels
    items={integrationPanels}
    ariaLabel="Integration settings sections"
    initialActiveId="dubbing"
    requestedActiveId={requestedPanelId}
    fillHeight
  >
    {#snippet panelIcon(panelId)}
      {#if panelId === 'dubbing'}
        <AudioLines size={18} aria-hidden="true" />
      {:else if panelId === 'media'}
        <Server size={18} aria-hidden="true" />
      {:else if panelId === 'alerts'}
        <BellRing size={18} aria-hidden="true" />
      {:else if panelId === 'subtitles'}
        <Captions size={18} aria-hidden="true" />
      {/if}
    {/snippet}

    {#snippet panelContent(panelId)}
      {#if panelId === 'dubbing'}
        <div class="integration-panel-body">
          <DubbingSettingsCard />
          <section class="dubbing-guide-card" aria-label="Dubarr workflow guide">
            <div class="guide-grid">
              <div class="guide-item">
                <h4>1. Connection &amp; webhook</h4>
                <p>
                  Flasharr stores only the service URL, encrypted API key, and import triggers here.
                </p>
              </div>
              <div class="guide-item">
                <h4>2. Voice &amp; GPU pipeline</h4>
                <p>
                  Open <strong>Dubarr Settings</strong> to manage TTS models, BYOK providers, mix
                  balance, and VRAM guardrails.
                </p>
              </div>
              <div class="guide-item">
                <h4>3. Queue &amp; Series Bible</h4>
                <p>
                  Track active dubbing jobs, voice casting, and subtitle archives in the Dubbing
                  workspace.
                </p>
              </div>
            </div>
            <div class="guide-foot">
              <a class="guide-link" href={resolve('/dubbing')}>
                <span>Open Dubbing workspace</span>
                <ArrowRight size={14} aria-hidden="true" />
              </a>
            </div>
          </section>
        </div>
      {:else if panelId === 'media'}
        <div class="integration-panel-body">
          <IntegrationCards
            {apiKeySet}
            plugins={pluginsStore.plugins}
            instances={pluginsStore.instances}
            statuses={pluginsStore.statuses}
            {recentChecks}
            {libraryOverview}
            {loading}
            {refreshing}
            {loadError}
            {testingInstanceIds}
            {togglingIds}
            sectionFilter="media"
            onRefresh={() => void reloadPlugins(false)}
            onOpenAdd={handleOpenAdd}
            onOpenEdit={handleOpenEdit}
            onTestInstance={(instance) => void handleTestInstance(instance)}
            onToggleEnabled={(instance) => void handleToggleEnabled(instance)}
            onRequestDelete={(instance) => {
              deleteTarget = instance;
            }}
          />
        </div>
      {:else if panelId === 'alerts'}
        <div class="integration-panel-body">
          <CalendarFeedCard />
          <AlertChannelsPanel
            plugins={pluginsStore.plugins}
            instances={pluginsStore.instances}
            statuses={pluginsStore.statuses}
            onOpenAdd={handleOpenAdd}
            onOpenEdit={handleOpenEdit}
            onToggleEnabled={(instance) => void handleToggleEnabled(instance)}
            onRequestDelete={(instance) => {
              deleteError = '';
              deleteTarget = instance;
            }}
          />
        </div>
      {:else if panelId === 'subtitles'}
        <div class="integration-panel-body">
          <IntegrationCards
            {apiKeySet}
            plugins={pluginsStore.plugins}
            instances={pluginsStore.instances}
            statuses={pluginsStore.statuses}
            {recentChecks}
            {libraryOverview}
            {loading}
            {refreshing}
            {loadError}
            {testingInstanceIds}
            {togglingIds}
            sectionFilter="subtitles"
            includeExtra
            onRefresh={() => void reloadPlugins(false)}
            onOpenAdd={handleOpenAdd}
            onOpenEdit={handleOpenEdit}
            onTestInstance={(instance) => void handleTestInstance(instance)}
            onToggleEnabled={(instance) => void handleToggleEnabled(instance)}
            onRequestDelete={(instance) => {
              deleteTarget = instance;
            }}
          />
        </div>
      {/if}
    {/snippet}
  </ExpandingPanels>
</div>

{#if modalTarget}
  {@const activeTarget = modalTarget}
  <Modal
    open={true}
    onClose={() => {
      modalTarget = null;
    }}
    maxWidth="560px"
    accent="var(--cui-primary)"
    ariaLabel={activeTarget.instance
      ? `Configure ${activeTarget.instance.name}`
      : `Add ${activeTarget.plugin.name}`}
  >
    {#snippet header()}
      <div class="modal-title-wrap">
        <span class="modal-title-icon"><SlidersHorizontal size={18} aria-hidden="true" /></span>
        <div>
          <h3>
            {activeTarget.instance
              ? `Configure ${activeTarget.instance.name}`
              : `Add ${activeTarget.plugin.name}`}
          </h3>
          <p class="modal-subtitle">{modalHintFor(activeTarget.plugin.plugin)}</p>
        </div>
      </div>
      <button
        type="button"
        class="close-btn"
        aria-label="Close configuration dialog"
        onclick={() => {
          modalTarget = null;
        }}
      >
        <X size={18} aria-hidden="true" />
      </button>
    {/snippet}

    <div class="plugin-form-host">
      {#key `${activeTarget.plugin.plugin}:${activeTarget.instance?.id ?? 'new'}`}
        <PluginInstanceForm
          plugin={activeTarget.plugin}
          instance={activeTarget.instance}
          onDone={() => void handleFormDone()}
          onCancel={() => {
            modalTarget = null;
          }}
          onRequestDelete={(inst) => {
            deleteError = '';
            deleteTarget = inst;
            modalTarget = null;
          }}
        />
      {/key}
    </div>
  </Modal>
{/if}

{#if deleteTarget}
  {@const target = deleteTarget}
  <Modal
    open={true}
    onClose={() => {
      if (!deleting) {
        deleteError = '';
        deleteTarget = null;
      }
    }}
    maxWidth="460px"
    accent="var(--cui-danger)"
    ariaLabel={`Delete ${target.name}`}
  >
    {#snippet header()}
      <div class="modal-title-wrap danger">
        <span class="modal-title-icon"><Trash2 size={18} aria-hidden="true" /></span>
        <h3>Delete {target.name}</h3>
      </div>
      <button
        type="button"
        class="close-btn"
        aria-label="Close delete dialog"
        disabled={deleting}
        onclick={() => {
          deleteError = '';
          deleteTarget = null;
        }}
      >
        <X size={18} aria-hidden="true" />
      </button>
    {/snippet}

    <div class="delete-body">
      <p class="delete-copy">
        Removing <strong>{target.name}</strong> permanently deletes its configuration and any encrypted
        secrets stored for it. Active downloads already in flight are not interrupted.
      </p>
      {#if deleteError}
        <p class="delete-error" role="alert">{deleteError}</p>
      {/if}
    </div>

    {#snippet footer()}
      <div class="delete-actions">
        <Button
          variant="ghost"
          size="sm"
          disabled={deleting}
          onclick={() => {
            deleteError = '';
            deleteTarget = null;
          }}
        >
          Cancel
        </Button>
        <Button variant="danger" size="sm" loading={deleting} onclick={() => void confirmDelete()}
          ><Trash2 size={16} aria-hidden="true" />
          Delete Integration
        </Button>
      </div>
    {/snippet}
  </Modal>
{/if}

<style>
  .integrations-expanding-wrap {
    width: 100%;
    flex: 1;
    min-width: 0;
    min-height: 0;
    display: flex;
    flex-direction: column;
    box-sizing: border-box;
  }

  .integration-panel-body {
    display: flex;
    flex-direction: column;
    gap: 16px;
    width: 100%;
    min-width: 0;
  }

  .dubbing-guide-card {
    display: flex;
    flex-direction: column;
    gap: 16px;
    padding: 20px 24px;
    border-radius: var(--cui-radius-card, 8px);
    border: 1px solid var(--cui-line);
    background: var(--cui-surface-1);
  }

  .guide-grid {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 16px;
  }

  .guide-item h4 {
    margin: 0 0 6px;
    font-family: var(--cui-font-heading);
    font-size: var(--cui-text-sm);
    font-weight: 600;
    color: var(--cui-text-primary);
  }

  .guide-item p {
    margin: 0;
    font-size: var(--cui-text-xs);
    line-height: 1.5;
    color: var(--cui-text-secondary);
  }

  .guide-foot {
    display: flex;
    justify-content: flex-end;
    padding-top: 12px;
    border-top: 1px solid var(--cui-line);
  }

  .guide-link {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: var(--cui-text-xs);
    font-weight: 600;
    color: var(--cui-primary);
    text-decoration: none;
  }

  .guide-link:hover {
    text-decoration: underline;
  }

  @media (max-width: 960px) {
    .guide-grid {
      grid-template-columns: 1fr;
    }
  }

  @media (max-width: 900px) {
    .integrations-expanding-wrap {
      flex: none;
      padding-bottom: var(--cui-space-md);
    }
  }

  .modal-title-wrap {
    display: flex;
    align-items: flex-start;
    gap: var(--cui-space-sm);
    min-width: 0;
  }

  .modal-title-icon {
    color: var(--cui-primary);
    font-size: var(--cui-text-xl);
    margin-top: 2px;
  }

  .modal-title-wrap.danger .modal-title-icon {
    color: var(--cui-danger);
  }

  .modal-title-wrap h3 {
    margin: 0;
    font-family: var(--cui-font-heading);
    font-size: var(--cui-text-lg);
    font-weight: 700;
    color: var(--cui-text-primary);
  }

  .modal-subtitle {
    margin: var(--cui-space-xxs) 0 0;
    color: var(--cui-text-secondary);
    font-size: var(--cui-text-xs);
    line-height: 1.4;
  }

  .delete-body {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-sm);
  }

  .delete-copy {
    margin: 0;
    color: var(--cui-text-secondary);
    font-size: var(--cui-text-sm);
    line-height: 1.55;
    overflow-wrap: anywhere;
  }

  .delete-error {
    margin: 0;
    padding: var(--cui-space-xs) var(--cui-space-sm);
    border-radius: var(--cui-radius-sm);
    border: 1px solid color-mix(in srgb, var(--cui-danger) 42%, var(--cui-line));
    background: color-mix(in srgb, var(--cui-danger) 10%, var(--cui-surface-1));
    color: var(--cui-danger);
    font-size: var(--cui-text-xs);
  }

  .delete-copy strong {
    color: var(--cui-text-primary);
  }

  .delete-actions {
    display: flex;
    justify-content: flex-end;
    gap: var(--cui-space-xs);
  }
</style>
