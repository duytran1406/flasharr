import { del, get, post, put } from './client';
import type { PluginInstanceDto } from './generated/PluginInstanceDto';
import type { HealthCheckDto } from './generated/HealthCheckDto';

export type StreamSourcePlugin = 'web_stream' | 'nuvio';
export interface StreamSourceInput {
  name: string;
  enabled: boolean;
  settings: Record<string, unknown>;
  /** Omitted fields retain stored secrets; null explicitly clears them. */
  secrets: Record<string, string | null>;
}

const path = (id: string) => `/api/plugin-instances/${encodeURIComponent(id)}`;

export async function listStreamSources(plugin: StreamSourcePlugin): Promise<PluginInstanceDto[]> {
  return (await get<PluginInstanceDto[]>('/api/plugin-instances')).filter(
    (instance) => instance.plugin === plugin,
  );
}

export function saveStreamSource(
  plugin: StreamSourcePlugin,
  input: StreamSourceInput,
  id?: string,
): Promise<PluginInstanceDto> {
  if (['headers', 'aes_key', 'api_key'].some((key) => key in input.settings)) {
    throw new Error('Secret fields must use encrypted secret storage.');
  }
  return id
    ? put<PluginInstanceDto>(path(id), input)
    : post<PluginInstanceDto>('/api/plugin-instances', { ...input, plugin });
}

export const deleteStreamSource = (id: string): Promise<void> => del(path(id));
export const testStreamSource = (id: string): Promise<HealthCheckDto> =>
  post<HealthCheckDto>(`${path(id)}/test`);

/** URL credentials belong in encrypted secrets, never public settings. */
export function publicSourceUrl(value: string): string {
  const text = value.trim();
  let url: URL;
  try {
    url = new URL(text);
  } catch {
    throw new Error('Enter a complete HTTPS URL.');
  }
  if (url.protocol !== 'https:' || url.username || url.password) {
    throw new Error('Use HTTPS without URL credentials.');
  }
  // ponytail: query credentials are not public settings; use encrypted headers instead.
  if (url.search || url.hash) throw new Error('Remove URL query parameters and fragments.');
  return text;
}

/** Validate without including supplied secret material in errors. */
export function parseSourceHeaders(value: string): string {
  let parsed: unknown;
  try {
    parsed = JSON.parse(value);
  } catch {
    throw new Error('Headers must be a JSON object of string values.');
  }
  if (!parsed || typeof parsed !== 'object' || Array.isArray(parsed)) {
    throw new Error('Headers must be a JSON object of string values.');
  }
  for (const [key, entry] of Object.entries(parsed)) {
    if (
      !/^[!#$%&'*+.^_`|~0-9A-Za-z-]+$/.test(key) ||
      typeof entry !== 'string' ||
      /[\r\n]/.test(entry)
    ) {
      throw new Error('Header names must be valid tokens; values must be single-line strings.');
    }
  }
  return JSON.stringify(parsed);
}
