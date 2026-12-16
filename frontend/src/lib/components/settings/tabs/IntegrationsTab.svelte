<script lang="ts">
  import { onMount } from 'svelte';
  import { Button, Modal } from '@media-set/core-ui';
  import { messageOf } from '$lib/api/fieldErrors';
  import type { HealthCheckDto } from '$lib/api/generated/HealthCheckDto';
  import type { PluginDto } from '$lib/api/generated/PluginDto';
  import type { PluginInstanceDto } from '$lib/api/generated/PluginInstanceDto';
  import IntegrationCards, {
    type RecentHealthCheck,
  } from '$lib/components/settings/IntegrationCards.svelte';
  import PluginInstanceForm from '$lib/components/settings/PluginInstanceForm.svelte';
  import type { LibraryOverview } from '$lib/stores/arr';
  import { pluginsStore } from '$lib/stores/plugins.svelte';
  import type { IntegrationStatusState } from '$lib/stores/system';
  import { toasts } from '$lib/stores/toasts';

  interface Props {
    integrationStatusValue?: IntegrationStatusState;
    libraryOverview?: LibraryOverview | null;
    indexerApiKey?: string;
  }

  let {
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
  let testingPluginSlugs = $state<Record<string, boolean>>({});
  let enablingSlugs = $state<Record<string, boolean>>({});
  let enablingAllPublic = $state(false);
  let togglingIds = $state<Record<string, boolean>>({});

  let recentChecks = $state<Record<string, RecentHealthCheck>>({});
  let unsavedChecks = $state<Record<string, HealthCheckDto>>({});

  let modalTarget = $state<{ plugin: PluginDto; instance?: PluginInstanceDto } | null>(null);
  let deleteTarget = $state<PluginInstanceDto | null>(null);
  let deleting = $state(false);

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

  async function handleQuickEnable(slug: string) {
    const descriptor = pluginsStore.pluginOf(slug);
    if (!descriptor) {
      toasts.error(`Plugin "${slug}" is not registered on this server.`);
      return;
    }
    enablingSlugs = { ...enablingSlugs, [slug]: true };
    try {
      await pluginsStore.create({
        plugin: descriptor.plugin,
        name: descriptor.name,
        enabled: true,
        settings: {},
        secrets: {},
      });
      await pluginsStore.load().catch(() => {});
      toasts.success(`${descriptor.name} enabled with default settings.`);
    } catch (err) {
      toasts.error(messageOf(err, `Could not enable ${descriptor.name}.`));
    } finally {
      enablingSlugs = { ...enablingSlugs, [slug]: false };
    }
  }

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

  async function handleTestZeroConfig(slug: string) {
    const label = pluginsStore.pluginOf(slug)?.name ?? slug;
    testingPluginSlugs = { ...testingPluginSlugs, [slug]: true };
    try {
      const result = await pluginsStore.testUnsaved(slug, { settings: {}, secrets: {} });
      unsavedChecks = { ...unsavedChecks, [slug]: result };
      if (result.healthy) {
        toasts.success(`${label}: ${result.message}`);
      } else {
        toasts.error(`${label}: ${result.message}`);
      }
    } catch (err) {
      const msg = messageOf(err, 'Default endpoint probe failed.');
      unsavedChecks = {
        ...unsavedChecks,
        [slug]: { healthy: false, message: msg, latency_ms: null },
      };
      toasts.error(`${label}: ${msg}`);
    } finally {
      testingPluginSlugs = { ...testingPluginSlugs, [slug]: false };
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
    try {
      await pluginsStore.remove(target.id);
      const restChecks = { ...recentChecks };
      delete restChecks[target.id];
      recentChecks = restChecks;
      deleteTarget = null;
      toasts.success(`${target.name} removed.`);
    } catch (err) {
      toasts.error(messageOf(err, `Could not delete ${target.name}.`));
    } finally {
      deleting = false;
    }
  }

  function modalHintFor(slug: string): string {
    switch (slug) {
      case 'jellyfin':
      case 'emby':
        return 'Set path_from and path_to when Flasharr and your media server mount the library at different container paths.';
      case 'torznab':
        return 'Supports torznab, newznab, and plain rss feed formats with automatic polite request pacing.';
      case 'opensubtitles':
      case 'subdl':
      case 'podnapisi':
        return 'Used by the embedded Bazarr-lite pipeline for Vietnamese (VI) and English (EN) subtitle sidecars.';
      case 'tmdb':
      case 'tvdb':
        return 'Secrets are stored encrypted. Leave the API key empty to fall back to the server environment variable.';
      case 'http_host':
        return 'Leave fields blank for direct HTTP/HTTPS downloads, or configure a debrid /unrestrict/link endpoint and auth headers.';
      default:
        return 'Changes apply live to the plugin registry without restarting Flasharr.';
    }
  }
</script>

<IntegrationCards
  plugins={pluginsStore.plugins}
  instances={pluginsStore.instances}
  statuses={pluginsStore.statuses}
  {recentChecks}
  {unsavedChecks}
  {libraryOverview}
  {loading}
  {refreshing}
  {loadError}
  {testingInstanceIds}
  {testingPluginSlugs}
  {enablingSlugs}
  {enablingAllPublic}
  {togglingIds}
  onRefresh={() => void reloadPlugins(false)}
  onQuickEnable={(slug) => void handleQuickEnable(slug)}
  onQuickEnableAllPublic={() => void handleQuickEnableAllPublic()}
  onOpenAdd={handleOpenAdd}
  onOpenEdit={handleOpenEdit}
  onTestInstance={(instance) => void handleTestInstance(instance)}
  onTestZeroConfig={(slug) => void handleTestZeroConfig(slug)}
  onToggleEnabled={(instance) => void handleToggleEnabled(instance)}
  onRequestDelete={(instance) => {
    deleteTarget = instance;
  }}
/>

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
      if (!deleting) deleteTarget = null;
    }}
    maxWidth="460px"
    accent="var(--cui-danger)"
    ariaLabel={`Delete ${target.name}`}
  >
    {#snippet header()}
      <div class="modal-title-wrap danger">
        <span class="material-icons modal-title-icon" aria-hidden="true">delete_outline</span>
        <h3>Delete {target.name}?</h3>
      </div>
      <button
        type="button"
        class="close-btn"
        aria-label="Close delete dialog"
        disabled={deleting}
        onclick={() => {
          deleteTarget = null;
        }}
      >
        <span class="material-icons" aria-hidden="true">close</span>
      </button>
    {/snippet}

    <p class="delete-copy">
      Removing <strong>{target.name}</strong> permanently deletes its instance configuration and any encrypted
      secrets stored for it. Active downloads already in flight are not interrupted.
    </p>

    {#snippet footer()}
      <div class="delete-actions">
        <Button
          variant="ghost"
          size="sm"
          disabled={deleting}
          onclick={() => {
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

  .delete-copy {
    margin: 0;
    color: var(--cui-text-secondary);
    font-size: var(--cui-text-sm);
    line-height: 1.55;
  }

  .delete-copy strong {
    color: var(--cui-text-primary);
  }

  .delete-actions {
    display: flex;
    justify-content: flex-end;
    gap: var(--cui-space-xs);
  }

  /* Styles shared with PluginInstanceForm inside the Modal body */
  .plugin-form-host :global(.form-grid) {
    display: grid;
    gap: var(--cui-space-md);
  }

  .plugin-form-host :global(.form-field) {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-xxs);
    color: var(--cui-text-secondary);
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-weight: 700;
    letter-spacing: 0.06em;
    text-transform: uppercase;
  }

  .plugin-form-host :global(.form-field input:not([type='checkbox'])),
  .plugin-form-host :global(.form-field select) {
    min-height: var(--cui-touch-min);
    padding: 0.55rem 0.75rem;
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-sm);
    background: var(--cui-input-bg);
    color: var(--cui-text-primary);
    font-family: var(--cui-font-body);
    font-size: var(--cui-text-sm);
    font-weight: 400;
    letter-spacing: normal;
    text-transform: none;
  }

  .plugin-form-host :global(.form-field input:not([type='checkbox']):focus-visible),
  .plugin-form-host :global(.form-field select:focus-visible) {
    outline: 2px solid var(--cui-primary);
    outline-offset: 1px;
    border-color: var(--cui-glass-border-active);
  }

  .plugin-form-host :global(.form-check) {
    display: flex;
    align-items: center;
    gap: var(--cui-space-xs);
    min-height: var(--cui-touch-min);
    padding: 0 var(--cui-space-sm);
    border: 1px solid var(--cui-glass-border);
    background: color-mix(in srgb, var(--cui-surface-1) 75%, transparent);
    color: var(--cui-text-primary);
    font-size: var(--cui-text-sm);
    cursor: pointer;
  }

  .plugin-form-host :global(.form-check input[type='checkbox']) {
    width: 18px;
    height: 18px;
    accent-color: var(--cui-primary);
    cursor: pointer;
  }

  .plugin-form-host :global(.field-help) {
    color: var(--cui-text-tertiary);
    font-family: var(--cui-font-body);
    font-size: var(--cui-text-xs);
    font-weight: 400;
    letter-spacing: normal;
    text-transform: none;
    line-height: 1.4;
  }

  .plugin-form-host :global(.field-error),
  .plugin-form-host :global(.form-error) {
    margin: 0;
    color: var(--cui-danger);
    font-family: var(--cui-font-body);
    font-size: var(--cui-text-xs);
    font-weight: 500;
    letter-spacing: normal;
    text-transform: none;
  }

  .plugin-form-host :global(.form-error),
  .plugin-form-host :global(.form-ok) {
    padding: var(--cui-space-xs) var(--cui-space-sm);
    border: 1px solid var(--cui-glass-border);
  }

  .plugin-form-host :global(.form-error) {
    border-color: color-mix(in srgb, var(--cui-danger) 40%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-danger) 10%, var(--cui-surface-1));
  }

  .plugin-form-host :global(.form-ok) {
    margin: 0;
    border-color: color-mix(in srgb, var(--cui-secondary) 35%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-secondary) 8%, var(--cui-surface-1));
    color: var(--cui-secondary);
    font-size: var(--cui-text-xs);
  }

  .plugin-form-host :global(.form-actions) {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--cui-space-xs);
    padding-top: var(--cui-space-xs);
  }
</style>
