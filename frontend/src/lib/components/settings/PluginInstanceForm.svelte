<!-- Lucian UX/UI Prompt #433 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#433 -->
<script lang="ts">
  import { Network, Trash2 } from 'lucide-svelte';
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
    type PluginFormState,
  } from './pluginForm';
  import { ALERT_TRIGGER_SPECS, isAlertPlugin, isTriggerFieldName } from './settingsUxHelpers';

  interface Props {
    plugin: PluginDto;
    /** The instance to edit; absent to create one. */
    instance?: PluginInstanceDto;
    onDone: () => void;
    onCancel?: () => void;
    onRequestDelete?: (instance: PluginInstanceDto) => void;
  }

  let { plugin, instance, onDone, onCancel, onRequestDelete }: Props = $props();

  function buildInitialState(p: PluginDto, inst?: PluginInstanceDto): PluginFormState {
    const base = initialForm(p, inst);
    if (isAlertPlugin(p.plugin)) {
      for (const spec of ALERT_TRIGGER_SPECS) {
        if (!(spec.key in base.values)) continue;
        if (!inst) {
          base.values[spec.key] = spec.defaultEnabled;
        } else if (typeof inst.settings[spec.key] !== 'boolean') {
          base.values[spec.key] = spec.defaultEnabled;
        }
      }
    }
    return base;
  }

  // The form is created once for the plugin and instance it opened with.
  // svelte-ignore state_referenced_locally
  let form = $state(buildInitialState(plugin, instance));
  let fields = $state<FieldErrors>({});
  let error = $state('');
  let saving = $state(false);
  let testing = $state(false);
  let testResult = $state<HealthCheckDto | null>(null);

  const isAlert = $derived(isAlertPlugin(plugin.plugin));
  const regularSettingFields = $derived(
    settingFields(plugin).filter((field) => !isAlert || !isTriggerFieldName(field.name)),
  );
  const allAlertTriggersSelected = $derived(
    isAlert && ALERT_TRIGGER_SPECS.every((spec) => form.values[spec.key] === true),
  );

  function selectAllAlertTriggers() {
    for (const spec of ALERT_TRIGGER_SPECS) {
      if (spec.key in form.values) {
        form.values[spec.key] = true;
      }
    }
  }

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

  function isMonoField(kind: string, name: string): boolean {
    if (kind === 'url' || kind === 'number') return true;
    const key = name.toLowerCase();
    return (
      key.includes('url') ||
      key.includes('path') ||
      key.includes('port') ||
      key.includes('host') ||
      key.includes('cidr') ||
      key.includes('key') ||
      key.includes('token')
    );
  }

  async function test() {
    error = '';
    testResult = null;
    const built = toTestPayload(plugin, form);
    fields = built.problems;
    if (Object.keys(built.problems).length > 0) return;
    const useStoredKey =
      instance &&
      ['jellyfin', 'emby', 'prowlarr'].includes(plugin.plugin) &&
      !built.payload.secrets.api_key;
    if (
      useStoredKey &&
      (form.cleared.includes('api_key') || built.payload.settings.url !== instance.settings.url)
    ) {
      fields = { api_key: 'Enter the API key to test a different server address.' };
      return;
    }
    testing = true;
    try {
      testResult = useStoredKey
        ? await pluginsStore.test(instance.id)
        : await pluginsStore.testUnsaved(plugin.plugin, built.payload);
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
  <label class="form-check u433-row">
    <input class="u433-in" type="checkbox" bind:checked={form.enabled} />
    <span class="u433-cb" aria-hidden="true">
      <svg viewBox="0 0 24 24"><path d="m5.5 12.5 4 4 9-9.5" /></svg>
    </span>
    <span>Enabled</span>
  </label>

  {#each regularSettingFields as field (field.name)}
    {#if field.kind === 'bool'}
      <label class="form-check u433-row">
        <input class="u433-in" type="checkbox" bind:checked={form.values[field.name] as boolean} />
        <span class="u433-cb" aria-hidden="true">
          <svg viewBox="0 0 24 24"><path d="m5.5 12.5 4 4 9-9.5" /></svg>
        </span>
        <span>{field.label}</span>
      </label>
    {:else}
      <label class="form-field">
        <span>{field.label}{field.required ? '' : ' (optional)'}</span>
        <input
          class:mono-input={isMonoField(field.kind, field.name)}
          bind:value={form.values[field.name] as string}
          type={field.kind === 'url' &&
          !(field.name === 'url' && ['jellyfin', 'emby', 'prowlarr'].includes(plugin.plugin))
            ? 'url'
            : 'text'}
          inputmode={field.kind === 'number' ? 'decimal' : undefined}
          spellcheck={isMonoField(field.kind, field.name) ? 'false' : undefined}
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
        class="mono-input"
        type="password"
        autocomplete="off"
        spellcheck="false"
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

  {#if isAlert}
    <fieldset class="triggers-fieldset">
      <div class="triggers-header">
        <legend>When to Send Notifications</legend>
        {#if !allAlertTriggersSelected}
          <button type="button" class="select-all-btn" onclick={selectAllAlertTriggers}>
            Enable all 5 events
          </button>
        {/if}
      </div>
      <div class="triggers-list">
        {#each ALERT_TRIGGER_SPECS as spec (spec.key)}
          {#if spec.key in form.values}
            <label class="form-check trigger-check u433-row">
              <input
                class="u433-in"
                type="checkbox"
                bind:checked={form.values[spec.key] as boolean}
              />
              <span class="u433-cb" aria-hidden="true">
                <svg viewBox="0 0 24 24"><path d="m5.5 12.5 4 4 9-9.5" /></svg>
              </span>
              <span class="trigger-copy">
                <strong>{spec.shortLabel}</strong>
                <small>{spec.description}</small>
              </span>
            </label>
          {/if}
        {/each}
      </div>
    </fieldset>
  {/if}

  {#if testResult}
    <p class={testResult.healthy ? 'form-ok' : 'form-error'} role="status">
      {testResult.healthy ? 'Test passed' : 'Test failed'}: {testResult.message}
    </p>
  {/if}
  {#if error}<p class="form-error" role="alert">{error}</p>{/if}

  <div class="form-actions">
    <div class="form-actions-left">
      {#if instance && onRequestDelete}
        <Button
          variant="danger"
          size="sm"
          disabled={saving || testing}
          onclick={() => onRequestDelete(instance)}
          ><Trash2 size={16} aria-hidden="true" />
          Delete
        </Button>
      {/if}
    </div>
    <div class="form-actions-right">
      <Button variant="secondary" size="sm" loading={testing} disabled={saving} onclick={test}
        ><Network size={16} aria-hidden="true" />
        Test
      </Button>
      <Button variant="ghost" size="sm" disabled={saving} onclick={() => (onCancel ?? onDone)()}>
        Cancel
      </Button>
      <Button variant="primary" size="sm" type="submit" loading={saving}>
        {instance ? 'Save' : 'Save'}
      </Button>
    </div>
  </div>
</form>

<style>
  .form-grid {
    display: grid;
    gap: var(--cui-space-md);
  }

  .form-field {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-xxs);
    color: var(--cui-text-secondary);
    font: 700 var(--cui-text-xs) / 1.2 var(--cui-font-mono);
    letter-spacing: 0.06em;
    text-transform: uppercase;
  }

  .form-field input:not([type='checkbox']) {
    min-height: var(--cui-touch-min);
    padding: 0.55rem 0.75rem;
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-sm);
    background: var(--cui-input-bg);
    color: var(--cui-text-primary);
    font: 400 var(--cui-text-sm) / 1.3 var(--cui-font-body);
    letter-spacing: normal;
    text-transform: none;
  }

  .form-field input.mono-input:not([type='checkbox']) {
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
  }

  .form-field input:not([type='checkbox']):focus-visible {
    outline: 2px solid var(--cui-primary);
    outline-offset: 1px;
    border-color: var(--cui-glass-border-active);
  }

  .form-check {
    position: relative;
    display: flex;
    align-items: center;
    gap: var(--cui-space-xs);
    min-height: var(--cui-touch-min);
    padding: 0 var(--cui-space-sm);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-sm);
    background: color-mix(in srgb, var(--cui-surface-1) 75%, transparent);
    color: var(--cui-text-primary);
    font-size: var(--cui-text-sm);
    cursor: pointer;
    user-select: none;
  }

  .triggers-fieldset {
    border: 1px solid color-mix(in srgb, var(--cui-primary) 24%, var(--cui-glass-border));
    border-radius: var(--cui-radius-control, 8px);
    padding: 0.75rem;
    margin: 0;
    background: color-mix(in srgb, var(--cui-primary) 3%, var(--cui-surface-1));
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
  }

  .triggers-header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 0.5rem;
    flex-wrap: wrap;
  }

  .triggers-fieldset legend {
    padding: 0;
    font: 800 0.68rem/1.2 var(--cui-font-mono);
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--cui-text-secondary);
  }

  .select-all-btn {
    padding: 3px 8px;
    border-radius: var(--cui-radius-sm, 6px);
    border: 1px solid color-mix(in srgb, var(--cui-primary) 38%, var(--cui-glass-border));
    background: var(--cui-surface-0);
    color: var(--cui-primary);
    font: 700 0.65rem/1.2 var(--cui-font-mono);
    cursor: pointer;
  }

  .select-all-btn:hover {
    border-color: var(--cui-primary);
  }

  .triggers-list {
    display: flex;
    flex-direction: column;
    gap: 0.4rem;
  }

  .trigger-check {
    align-items: flex-start;
    padding: 0.5rem 0.65rem;
  }

  .trigger-copy {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }

  .trigger-copy strong {
    font-size: 0.8rem;
    color: var(--cui-text-primary);
  }

  .trigger-copy small {
    font-size: 0.72rem;
    line-height: 1.35;
    color: var(--cui-text-secondary);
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

  .secret-label {
    display: flex;
    align-items: center;
    gap: 0.5rem;
  }

  .field-help {
    color: var(--cui-text-tertiary);
    font: 400 var(--cui-text-xs) / 1.4 var(--cui-font-body);
    letter-spacing: normal;
    text-transform: none;
  }

  .field-error,
  .form-error {
    margin: 0;
    color: var(--cui-danger);
    font: 500 var(--cui-text-xs) / 1.4 var(--cui-font-body);
    letter-spacing: normal;
    text-transform: none;
  }

  .form-error {
    padding: var(--cui-space-xs) var(--cui-space-sm);
    border: 1px solid color-mix(in srgb, var(--cui-danger) 40%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-danger) 10%, var(--cui-surface-1));
  }

  .form-ok {
    margin: 0;
    padding: var(--cui-space-xs) var(--cui-space-sm);
    border: 1px solid color-mix(in srgb, var(--cui-secondary) 35%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-secondary) 8%, var(--cui-surface-1));
    color: var(--cui-secondary);
    font-size: var(--cui-text-xs);
  }

  .form-actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--cui-space-xs);
    padding-top: var(--cui-space-sm);
    border-top: 1px solid var(--cui-glass-border);
  }

  .form-actions-left,
  .form-actions-right {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--cui-space-xs);
  }

  .form-actions-right {
    margin-left: auto;
  }
</style>
