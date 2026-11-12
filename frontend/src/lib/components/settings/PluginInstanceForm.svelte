<script lang="ts">
  /**
   * Creates or edits one plugin instance. The fields come from the plugin's
   * schema (`GET /api/plugins`), so a new plugin needs no frontend change.
   * Secret fields are write-only: they show "set" or "not set", an empty input
   * keeps the stored value, and "Clear" removes it.
   */
  import { Badge, Button } from '@media-set/core-ui';
  import { fieldErrorsOf, messageOf, type FieldErrors } from '$lib/api/fieldErrors';
  import type { HealthCheckDto } from '$lib/api/generated/HealthCheckDto';
  import type { PluginDto } from '$lib/api/generated/PluginDto';
  import type { PluginInstanceDto } from '$lib/api/generated/PluginInstanceDto';
  import { pluginsStore } from '$lib/stores/plugins.svelte';
  import {
    initialForm,
    secretFields,
    secretIsSet,
    settingFields,
    toCreatePayload,
    toTestPayload,
    toUpdatePayload,
  } from './pluginForm';

  interface Props {
    plugin: PluginDto;
    /** The instance to edit; absent to create one. */
    instance?: PluginInstanceDto;
    onDone: () => void;
  }

  let { plugin, instance, onDone }: Props = $props();

  // The form is created once for the plugin and instance it opened with.
  // svelte-ignore state_referenced_locally
  let form = $state(initialForm(plugin, instance));
  let fields = $state<FieldErrors>({});
  let error = $state('');
  let saving = $state(false);
  let testing = $state(false);
  let testResult = $state<HealthCheckDto | null>(null);

  function toggleClear(name: string) {
    form.cleared = form.cleared.includes(name)
      ? form.cleared.filter((item) => item !== name)
      : [...form.cleared, name];
  }

  /** Builds the payload and stores it; `false` when the browser already found problems. */
  async function submit(): Promise<boolean> {
    if (instance) {
      const built = toUpdatePayload(plugin, form);
      fields = built.problems;
      if (Object.keys(built.problems).length > 0) return false;
      await pluginsStore.update(instance.id, built.payload);
    } else {
      const built = toCreatePayload(plugin, form);
      fields = built.problems;
      if (Object.keys(built.problems).length > 0) return false;
      await pluginsStore.create(built.payload);
    }
    return true;
  }

  async function save(event: SubmitEvent) {
    event.preventDefault();
    error = '';
    saving = true;
    try {
      if (await submit()) onDone();
    } catch (err) {
      const problems = fieldErrorsOf(err);
      if (problems) fields = problems;
      else error = messageOf(err, 'The integration could not be saved.');
    } finally {
      saving = false;
    }
  }

  async function test() {
    error = '';
    testResult = null;
    const built = toTestPayload(plugin, form);
    fields = built.problems;
    if (Object.keys(built.problems).length > 0) return;
    testing = true;
    try {
      testResult = await pluginsStore.testUnsaved(plugin.plugin, built.payload);
    } catch (err) {
      const problems = fieldErrorsOf(err);
      if (problems) fields = problems;
      else error = messageOf(err, 'The test could not run.');
    } finally {
      testing = false;
    }
  }
</script>

<form class="form-grid" onsubmit={save}>
  <label class="form-field">
    <span>Name</span>
    <input bind:value={form.name} maxlength="64" required />
    {#if fields.name}<span class="field-error">{fields.name}</span>{/if}
  </label>
  <label class="form-check">
    <input type="checkbox" bind:checked={form.enabled} /> Enabled
  </label>

  {#each settingFields(plugin) as field (field.name)}
    {#if field.kind === 'bool'}
      <label class="form-check">
        <input type="checkbox" bind:checked={form.values[field.name] as boolean} />
        {field.label}
      </label>
    {:else}
      <label class="form-field">
        <span>{field.label}{field.required ? '' : ' (optional)'}</span>
        <input
          bind:value={form.values[field.name] as string}
          type={field.kind === 'url' ? 'url' : 'text'}
          inputmode={field.kind === 'number' ? 'decimal' : undefined}
          required={field.required}
        />
        {#if field.help}<span class="field-help">{field.help}</span>{/if}
        {#if fields[field.name]}<span class="field-error">{fields[field.name]}</span>{/if}
      </label>
    {/if}
  {/each}

  {#each secretFields(plugin) as field (field.name)}
    {@const isSet = secretIsSet(instance, field.name)}
    <label class="form-field">
      <span class="secret-label">
        {field.label}
        <Badge
          variant={form.cleared.includes(field.name) ? 'warning' : isSet ? 'success' : 'grey'}
          text={form.cleared.includes(field.name) ? 'will be cleared' : isSet ? 'set' : 'not set'}
          size="sm"
        />
      </span>
      <input
        type="password"
        autocomplete="off"
        bind:value={form.secrets[field.name]}
        placeholder={isSet ? 'Leave empty to keep the stored value' : ''}
        required={field.required && !isSet}
      />
      {#if field.help}<span class="field-help">{field.help}</span>{/if}
      {#if fields[field.name]}<span class="field-error">{fields[field.name]}</span>{/if}
    </label>
    {#if instance && isSet && !field.required}
      <Button variant="ghost" size="sm" onclick={() => toggleClear(field.name)}>
        {form.cleared.includes(field.name) ? 'Keep stored value' : `Clear ${field.label}`}
      </Button>
    {/if}
  {/each}

  {#if testResult}
    <p class={testResult.healthy ? 'form-ok' : 'form-error'} role="status">
      {testResult.healthy ? 'Test passed' : 'Test failed'}: {testResult.message}
    </p>
  {/if}
  {#if error}<p class="form-error" role="alert">{error}</p>{/if}

  <div class="form-actions">
    <Button variant="primary" type="submit" loading={saving}>{instance ? 'Save' : 'Add'}</Button>
    <Button variant="secondary" icon="network_check" loading={testing} onclick={test}>Test</Button>
    <Button variant="ghost" onclick={onDone}>Cancel</Button>
  </div>
</form>

<style>
  .secret-label {
    display: flex;
    align-items: center;
    gap: 0.5rem;
  }
</style>
