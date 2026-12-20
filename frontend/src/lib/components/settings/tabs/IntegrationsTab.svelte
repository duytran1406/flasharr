<script lang="ts">
  import { onMount } from 'svelte';
  import { Button, Modal } from '@media-set/core-ui';
  import { messageOf } from '$lib/api/fieldErrors';
  import type { PluginDto } from '$lib/api/generated/PluginDto';
  import type { PluginInstanceDto } from '$lib/api/generated/PluginInstanceDto';
  import AlertChannelsPanel from '$lib/components/settings/AlertChannelsPanel.svelte';
  import CalendarFeedCard from '$lib/components/settings/CalendarFeedCard.svelte';
  import IntegrationCards, {
    type IntegrationsMode,
    type RecentHealthCheck,
  } from '$lib/components/settings/IntegrationCards.svelte';
  import PluginInstanceForm from '$lib/components/settings/PluginInstanceForm.svelte';
  import type { LibraryOverview } from '$lib/stores/arr';
  import { pluginsStore } from '$lib/stores/plugins.svelte';
  import type { IntegrationStatusState } from '$lib/stores/system';
  import { toasts } from '$lib/stores/toasts';

  interface Props {
    mode?: IntegrationsMode;
    apiKeySet?: boolean | null;
    integrationStatusValue?: IntegrationStatusState;
    libraryOverview?: LibraryOverview | null;
    indexerApiKey?: string;
  }

  let {
    mode = 'integrations',
    apiKeySet = null,
    integrationStatusValue = undefined,
    libraryOverview = null,
    indexerApiKey = $bindable(''),
  }: Props = $props();

  function retainLegacyPropCompat() {
    return [integrationStatusValue, indexerApiKey];
  }
  void retainLegacyPropCompat;

  const PUBLIC_TRACKER_SLUGS = ['nyaa', 'subsplease', 'yts', 'eztv', 'x1337'] as const;

  let loading = $state(false);
  let refreshing = $state(false);
  let loadError = $state('');

  let testingInstanceIds = $state<Record<string, boolean>>({});
  let enablingAllPublic = $state(false);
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

  async function handleQuickEnableAllPublic() {
    const missing = PUBLIC_TRACKER_SLUGS.map((slug) => pluginsStore.pluginOf(slug)).filter(
      (descriptor): descriptor is PluginDto =>
        descriptor !== undefined &&
        !pluginsStore.instances.some((instance) => instance.plugin === descriptor.plugin),
    );
    if (missing.length === 0) return;

    enablingAllPublic = true;
    let createdCount = 0;
    let firstFailure = '';
    try {
      for (const descriptor of missing) {
        try {
          await pluginsStore.create({
            plugin: descriptor.plugin,
            name: descriptor.name,
            enabled: true,
            settings: {},
            secrets: {},
          });
          createdCount += 1;
        } catch (err) {
          if (!firstFailure) {
            firstFailure = messageOf(err, `Could not enable ${descriptor.name}.`);
          }
        }
      }
      await pluginsStore.load().catch(() => {});
      if (createdCount > 0) {
        toasts.success(
          `Enabled ${createdCount} built-in public tracker${createdCount === 1 ? '' : 's'} with default settings.`,
        );
      }
      if (firstFailure) {
        toasts.error(firstFailure);
      }
    } finally {
      enablingAllPublic = false;
    }
  }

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
      case 'torznab':
      case 'rss':
        return 'Supports Torznab, Newznab, and plain RSS feed formats with automatic polite request pacing.';
      case 'opensubtitles':
      case 'subdl':
      case 'podnapisi':
        return 'Used by the embedded Bazarr-lite pipeline for Vietnamese (VI) and English (EN) subtitle sidecars.';
      case 'http_host':
        return 'Leave fields blank for direct HTTP/HTTPS downloads, or configure a debrid /unrestrict/link endpoint and auth headers.';
      default:
        return 'Changes apply live without restarting Flasharr.';
    }
  }
</script>

<div class="integrations-tab-shell">
  {#if mode === 'integrations'}
    <!-- Promoted to Top: Push Notifications & Calendar .ics Feed -->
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

    <CalendarFeedCard />
  {/if}

  <IntegrationCards
    {mode}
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
    {enablingAllPublic}
    {togglingIds}
    onRefresh={() => void reloadPlugins(false)}
    onQuickEnableAllPublic={() => void handleQuickEnableAllPublic()}
    onOpenAdd={handleOpenAdd}
    onOpenEdit={handleOpenEdit}
    onTestInstance={(instance) => void handleTestInstance(instance)}
    onToggleEnabled={(instance) => void handleToggleEnabled(instance)}
    onRequestDelete={(instance) => {
      deleteTarget = instance;
    }}
  />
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
        <span class="material-icons modal-title-icon" aria-hidden="true">tune</span>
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
        <span class="material-icons" aria-hidden="true">close</span>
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
        <span class="material-icons modal-title-icon" aria-hidden="true">delete_outline</span>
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
        <span class="material-icons" aria-hidden="true">close</span>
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
        <Button
          variant="danger"
          size="sm"
          icon="delete"
          loading={deleting}
          onclick={() => void confirmDelete()}
        >
          Delete Integration
        </Button>
      </div>
    {/snippet}
  </Modal>
{/if}

<style>
  .integrations-tab-shell {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-md);
    width: 100%;
    max-width: 1280px;
    margin: 0 auto;
    min-width: 0;
    padding-bottom: var(--cui-space-xl);
  }

  .modal-title-wrap {
    display: flex;
    align-items: flex-start;
    gap: var(--cui-space-sm);
    min-width: 0;
  }

  .modal-title-icon {
    color: var(--cui-primary);
    font-size: 1.25rem;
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
    border: 1px solid color-mix(in srgb, var(--cui-danger) 42%, var(--cui-glass-border));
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
