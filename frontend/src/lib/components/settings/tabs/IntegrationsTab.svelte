<script lang="ts">
  /**
   * Settings → Integrations: every configured plugin instance with its health,
   * and one generic form to add, edit and test them.
   */
  import { onMount } from 'svelte';
  import { Badge, Button } from '@media-set/core-ui';
  import { messageOf } from '$lib/api/fieldErrors';
  import type { PluginInstanceDto } from '$lib/api/generated/PluginInstanceDto';
  import { pluginsStore } from '$lib/stores/plugins.svelte';
  import PluginInstanceForm from '../PluginInstanceForm.svelte';
  import SettingsCard from '../SettingsCard.svelte';

  /** `null`: no form open; `{ plugin }`: adding; `{ plugin, instance }`: editing. */
  let editing = $state<{ plugin: string; instance?: PluginInstanceDto } | null>(null);
  let newPlugin = $state('');
  let error = $state('');
  let busy = $state<string | null>(null);

  onMount(() => {
    if (!pluginsStore.loaded) {
      pluginsStore
        .load()
        .catch((err) => (error = messageOf(err, 'Integrations could not be loaded.')));
    }
  });

  function health(id: string): {
    text: string;
    variant: 'success' | 'danger' | 'grey';
    title: string;
  } {
    const check = pluginsStore.statuses[id]?.last_check;
    if (!check) return { text: 'not checked yet', variant: 'grey', title: '' };
    return {
      text: check.healthy ? 'healthy' : 'unhealthy',
      variant: check.healthy ? 'success' : 'danger',
      title: check.message,
    };
  }

  async function run(id: string, action: () => Promise<unknown>, failure: string) {
    busy = id;
    error = '';
    try {
      await action();
    } catch (err) {
      error = messageOf(err, failure);
    } finally {
      busy = null;
    }
  }

  function remove(instance: PluginInstanceDto) {
    if (!window.confirm(`Delete "${instance.name}" and its stored credentials?`)) return;
    void run(
      instance.id,
      () => pluginsStore.remove(instance.id),
      'The integration could not be deleted.',
    );
  }
</script>

<SettingsCard
  title="Integrations"
  description="Accounts and services Flasharr uses. Health is checked by the server every minute."
>
  {#if error}<p class="form-error" role="alert">{error}</p>{/if}

  {#if pluginsStore.loaded && pluginsStore.instances.length === 0}
    <p class="field-help">No integrations are configured.</p>
  {/if}

  <ul class="instances">
    {#each pluginsStore.instances as instance (instance.id)}
      {@const status = health(instance.id)}
      <li>
        <div class="summary">
          <strong>{instance.name}</strong>
          <span class="type">{pluginsStore.pluginOf(instance.plugin)?.name ?? instance.plugin}</span
          >
          {#if !instance.enabled}<Badge variant="grey" text="disabled" size="sm" />{/if}
          <Badge variant={status.variant} text={status.text} title={status.title} size="sm" />
        </div>
        <div class="form-actions">
          <Button
            size="sm"
            variant="secondary"
            icon="network_check"
            loading={busy === instance.id}
            onclick={() =>
              run(instance.id, () => pluginsStore.test(instance.id), 'The test could not run.')}
            >Test</Button
          >
          <Button
            size="sm"
            variant="ghost"
            icon="edit"
            onclick={() => (editing = { plugin: instance.plugin, instance })}>Edit</Button
          >
          <Button size="sm" variant="ghost" icon="delete" onclick={() => remove(instance)}
            >Delete</Button
          >
        </div>
        {#if editing?.instance?.id === instance.id}
          {@const plugin = pluginsStore.pluginOf(instance.plugin)}
          {#if plugin}
            <PluginInstanceForm {plugin} {instance} onDone={() => (editing = null)} />
          {:else}
            <p class="form-error">This build no longer has the plugin "{instance.plugin}".</p>
          {/if}
        {/if}
      </li>
    {/each}
  </ul>
</SettingsCard>

<SettingsCard title="Add an integration">
  {#if pluginsStore.loaded && pluginsStore.plugins.length === 0}
    <p class="field-help">
      This build has no integrations yet. They arrive with their milestones: Fshare first, then
      TMDB, Prowlarr, Stremio add-ons, TorBox, qBittorrent, Sonarr and Radarr.
    </p>
  {:else if editing && !editing.instance}
    {@const plugin = pluginsStore.pluginOf(editing.plugin)}
    {#if plugin}<PluginInstanceForm {plugin} onDone={() => (editing = null)} />{/if}
  {:else}
    <div class="form-actions">
      <label class="form-field">
        <span>Type</span>
        <select bind:value={newPlugin}>
          <option value="" disabled>Choose a type</option>
          {#each pluginsStore.plugins as plugin (plugin.plugin)}
            <option value={plugin.plugin}>{plugin.name}</option>
          {/each}
        </select>
      </label>
      <Button
        variant="primary"
        icon="add"
        disabled={!newPlugin}
        onclick={() => (editing = { plugin: newPlugin })}
      >
        Add
      </Button>
    </div>
  {/if}
</SettingsCard>

<style>
  .instances {
    display: flex;
    flex-direction: column;
    gap: 0.75rem;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .instances li {
    display: flex;
    flex-direction: column;
    gap: 0.75rem;
    padding: 0.85rem 1rem;
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-md);
  }

  .summary {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.6rem;
    color: var(--cui-text-primary);
  }

  .type {
    color: var(--cui-text-secondary);
    font-size: 0.85rem;
  }
</style>
