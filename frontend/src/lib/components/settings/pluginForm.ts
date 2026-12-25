/**
 * The mapping behind `PluginInstanceForm.svelte`: a plugin's field schema,
 * the values the user typed, and the payloads the API expects.
 *
 * Secrets are write-only. The form never receives their values, only whether
 * they are set. On update, an empty secret input keeps the stored value (the
 * field is left out of the payload); "clear" sends `null`.
 */

import type { CreatePluginInstance } from '$lib/api/generated/CreatePluginInstance';
import type { FieldSpecDto } from '$lib/api/generated/FieldSpecDto';
import type { PluginDto } from '$lib/api/generated/PluginDto';
import type { PluginInstanceDto } from '$lib/api/generated/PluginInstanceDto';
import type { TestPluginSettings } from '$lib/api/generated/TestPluginSettings';
import type { UpdatePluginInstance } from '$lib/api/generated/UpdatePluginInstance';

/** Text, URL and number fields are edited as strings; bool fields as booleans. */
export type FieldValue = string | boolean;

export interface PluginFormState {
  name: string;
  enabled: boolean;
  /** Non-secret fields. */
  values: Record<string, FieldValue>;
  /** Secret inputs; empty means "keep" on update. */
  secrets: Record<string, string>;
  /** Secrets the user asked to clear (update only). */
  cleared: string[];
}

export function settingFields(plugin: PluginDto): FieldSpecDto[] {
  return plugin.fields.filter((field) => !field.secret);
}

export function secretFields(plugin: PluginDto): FieldSpecDto[] {
  return plugin.fields.filter((field) => field.secret);
}

function initialValue(field: FieldSpecDto, stored: unknown): FieldValue {
  if (field.kind === 'bool') return stored === true;
  if (stored === null || stored === undefined) return '';
  return String(stored);
}

/** The form for a new instance of `plugin`, or for editing `instance`. */
export function initialForm(plugin: PluginDto, instance?: PluginInstanceDto): PluginFormState {
  const values: Record<string, FieldValue> = {};
  for (const field of settingFields(plugin)) {
    values[field.name] = initialValue(field, instance?.settings[field.name]);
  }
  const secrets: Record<string, string> = {};
  for (const field of secretFields(plugin)) secrets[field.name] = '';
  return {
    name: instance?.name ?? plugin.name,
    enabled: instance?.enabled ?? true,
    values,
    secrets,
    cleared: [],
  };
}

/** Bare LAN addresses use HTTP. Keep explicit reverse proxy URLs and ports intact. */
export function serviceUrl(raw: string, defaultPort: number): string {
  const text = raw.trim();
  const explicit = text.includes('://');
  if (!text || /[\s\\?#@]/.test(text) || (!explicit && text.startsWith('/'))) return '';
  try {
    const url = new URL(explicit ? text : `http://${text}`);
    if (!['http:', 'https:'].includes(url.protocol) || url.port === '0') return '';
    if (!explicit && !/:\d+$/.test(text.split('/')[0] ?? '')) url.port = String(defaultPort);
    return url.href.replace(/\/+$/, '');
  } catch {
    return '';
  }
}

const SERVICE_DEFAULT_PORTS: Record<string, number> = {
  jellyfin: 8096,
  emby: 8096,
  prowlarr: 9696,
  bazarr: 6767,
};

function pluginSettings(plugin: PluginDto, form: PluginFormState) {
  const built = toSettings(plugin.fields, form.values);
  const defaultPort = SERVICE_DEFAULT_PORTS[plugin.plugin];
  if (defaultPort !== undefined) {
    const url = serviceUrl(String(built.settings.url ?? ''), defaultPort);
    if (url) built.settings.url = url;
    else
      built.problems.url =
        'Enter a host, IP:port or HTTP(S) URL without credentials or query parameters.';
  }
  return built;
}

/** Whether a stored secret is set, per the instance the API returned. */
export function secretIsSet(instance: PluginInstanceDto | undefined, name: string): boolean {
  return instance?.secrets.some((secret) => secret.name === name && secret.set) ?? false;
}

/**
 * The settings object for the API, and problems the browser can see before
 * sending (a number field that is not a number). Empty optional fields are `null`.
 */
export function toSettings(
  fields: FieldSpecDto[],
  values: Record<string, FieldValue>,
): { settings: Record<string, unknown>; problems: Record<string, string> } {
  const settings: Record<string, unknown> = {};
  const problems: Record<string, string> = {};
  for (const field of fields) {
    if (field.secret) continue;
    const value = values[field.name];
    if (field.kind === 'bool') {
      settings[field.name] = value === true;
      continue;
    }
    const text = typeof value === 'string' ? value.trim() : '';
    if (text === '') {
      settings[field.name] = null;
    } else if (field.kind === 'number') {
      const number = Number(text);
      if (Number.isFinite(number)) settings[field.name] = number;
      else problems[field.name] = 'Must be a number.';
    } else {
      settings[field.name] = text;
    }
  }
  return { settings, problems };
}

/**
 * Secrets for a create or update. A typed value is sent; an empty input is left
 * out (keep the stored value); a cleared secret is sent as `null` (update only).
 */
export function toSecrets(
  fields: FieldSpecDto[],
  form: Pick<PluginFormState, 'secrets' | 'cleared'>,
  mode: 'create' | 'update',
): Record<string, string | null> {
  const secrets: Record<string, string | null> = {};
  for (const field of fields) {
    if (!field.secret) continue;
    const typed = form.secrets[field.name] ?? '';
    if (typed.trim() !== '') secrets[field.name] = typed;
    else if (mode === 'update' && form.cleared.includes(field.name)) secrets[field.name] = null;
  }
  return secrets;
}

export function toCreatePayload(
  plugin: PluginDto,
  form: PluginFormState,
): { payload: CreatePluginInstance; problems: Record<string, string> } {
  const { settings, problems } = pluginSettings(plugin, form);
  const payload: CreatePluginInstance = {
    plugin: plugin.plugin,
    name: form.name.trim(),
    enabled: form.enabled,
    settings,
    secrets: toSecrets(plugin.fields, form, 'create'),
  };
  return { payload, problems };
}

export function toUpdatePayload(
  plugin: PluginDto,
  form: PluginFormState,
): { payload: UpdatePluginInstance; problems: Record<string, string> } {
  const { settings, problems } = pluginSettings(plugin, form);
  const payload: UpdatePluginInstance = {
    name: form.name.trim(),
    enabled: form.enabled,
    settings,
    secrets: toSecrets(plugin.fields, form, 'update'),
  };
  return { payload, problems };
}

/** Unsaved settings to test. Only typed secrets can be tested before saving. */
export function toTestPayload(
  plugin: PluginDto,
  form: PluginFormState,
): { payload: TestPluginSettings; problems: Record<string, string> } {
  const { settings, problems } = pluginSettings(plugin, form);
  const secrets: Record<string, string> = {};
  for (const [name, value] of Object.entries(toSecrets(plugin.fields, form, 'create'))) {
    if (value !== null) secrets[name] = value;
  }
  return { payload: { settings, secrets }, problems };
}
