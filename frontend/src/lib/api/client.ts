/**
 * The API client. New code calls the server only through these functions
 * (ARCHITECTURE section 11); the architecture guard rejects `fetch(` elsewhere.
 *
 * - Every request sends the session cookie (`credentials: 'same-origin'`).
 * - Every non-2xx response throws an `ApiError` parsed from the standard error body.
 * - On `session_required`, and only that code, the user is sent to log in once.
 * - Nothing is written to the console (ACCEPTANCE B-RT-07).
 */

import { ApiError, errorFromResponse } from './errors';
import type { ActionRequest } from './generated/ActionRequest';
import type { ActionResponse } from './generated/ActionResponse';
import type { InstanceDto } from './generated/InstanceDto';
import type { TorrentListQuery } from './generated/TorrentListQuery';
import type { TorrentListResponse } from './generated/TorrentListResponse';

/** Query string values; `undefined` and `null` are left out. */
export type Query = Record<string, string | number | boolean | null | undefined>;

export interface RequestOptions {
  query?: Query;
  signal?: AbortSignal;
  headers?: Record<string, string>;
}

export interface ClientConfig {
  /** Prefix for every path, without a trailing slash. Default: same origin. */
  baseUrl: string;
  /** The fetch implementation. Tests replace it. */
  fetch: typeof fetch;
  /**
   * Called once when the server answers `session_required`. The default sends
   * the browser to the root page, where the layout shows the login gate.
   */
  onSessionRequired: () => void;
}

/** Where the default handler sends the user. The root layout shows the login gate. */
export const LOGIN_PATH = '/';

function defaultSessionRequired(): void {
  if (typeof window === 'undefined') return;
  const here = `${window.location.pathname}${window.location.search}`;
  if (window.location.pathname === LOGIN_PATH) {
    window.location.reload();
    return;
  }
  window.location.assign(`${LOGIN_PATH}?next=${encodeURIComponent(here)}`);
}

const defaults: ClientConfig = {
  baseUrl: '',
  fetch: (...args) => globalThis.fetch(...args),
  onSessionRequired: defaultSessionRequired,
};

let config: ClientConfig = { ...defaults };
let sessionRedirectDone = false;

/** Replaces parts of the configuration. The app sets `onSessionRequired`; tests set `fetch`. */
export function configureClient(changes: Partial<ClientConfig>): void {
  config = { ...config, ...changes };
}

/** Restores the defaults and re-arms the session redirect. For tests and after a login. */
export function resetClient(): void {
  config = { ...defaults };
  sessionRedirectDone = false;
}

/** Re-arms the session redirect, for example after the user logged in again. */
export function rearmSessionRedirect(): void {
  sessionRedirectDone = false;
}

function buildUrl(path: string, query?: Query): string {
  const url = `${config.baseUrl}${path}`;
  if (!query) return url;
  const params = new URLSearchParams();
  for (const [key, value] of Object.entries(query)) {
    if (value !== undefined && value !== null) params.append(key, String(value));
  }
  const text = params.toString();
  return text ? `${url}${url.includes('?') ? '&' : '?'}${text}` : url;
}

function handleSessionRequired(): void {
  if (sessionRedirectDone) return;
  sessionRedirectDone = true;
  config.onSessionRequired();
}

async function send(
  method: string,
  path: string,
  body: unknown,
  options: RequestOptions = {},
): Promise<Response> {
  const headers: Record<string, string> = { Accept: 'application/json', ...options.headers };
  const init: RequestInit = { method, headers, credentials: 'same-origin', signal: options.signal };
  if (body !== undefined) {
    headers['Content-Type'] = 'application/json';
    init.body = JSON.stringify(body);
  }
  try {
    return await config.fetch(buildUrl(path, options.query), init);
  } catch (error) {
    // A cancelled request is not a failure of the server; let the caller see the abort.
    if (error instanceof DOMException && error.name === 'AbortError') throw error;
    throw new ApiError('network_error', 'The server could not be reached.', 0);
  }
}

async function parseBody<T>(response: Response): Promise<T> {
  if (response.status === 204) return undefined as T;
  const text = await response.text();
  if (text === '') return undefined as T;
  try {
    return JSON.parse(text) as T;
  } catch {
    throw new ApiError(
      'unexpected_response',
      'The server sent a reply that is not JSON.',
      response.status,
    );
  }
}

async function request<T>(
  method: string,
  path: string,
  body: unknown,
  options?: RequestOptions,
): Promise<T> {
  const response = await send(method, path, body, options);
  if (!response.ok) {
    const error = await errorFromResponse(response);
    if (error.code === 'session_required') handleSessionRequired();
    throw error;
  }
  return parseBody<T>(response);
}

/** `GET path`. The type argument is the response type, usually from `./generated`. */
export function get<T>(path: string, options?: RequestOptions): Promise<T> {
  return request<T>('GET', path, undefined, options);
}

export function post<T>(path: string, body?: unknown, options?: RequestOptions): Promise<T> {
  return request<T>('POST', path, body, options);
}

export function put<T>(path: string, body?: unknown, options?: RequestOptions): Promise<T> {
  return request<T>('PUT', path, body, options);
}

export function patch<T>(path: string, body?: unknown, options?: RequestOptions): Promise<T> {
  return request<T>('PATCH', path, body, options);
}

export function del<T = void>(path: string, options?: RequestOptions): Promise<T> {
  return request<T>('DELETE', path, undefined, options);
}

/** All verbs as one object, for `import { api } from '$lib/api/client'`. */
export const api = { get, post, put, patch, del };

/**
 * `GET /api/torrents` (spec section 15.1). Facet filters are repeated query
 * params (`state=a&state=b`), so the URL is built here rather than through
 * `RequestOptions.query`, which appends each key once.
 */
export function listTorrents(
  query: Partial<TorrentListQuery>,
  options?: Omit<RequestOptions, 'query'>,
): Promise<TorrentListResponse> {
  const params = new URLSearchParams();
  const add = (key: string, value: string | number | null | undefined) => {
    if (value !== null && value !== undefined && value !== '') params.append(key, String(value));
  };
  add('sort', query.sort ?? undefined);
  add('order', query.order ?? undefined);
  add('limit', query.limit ?? undefined);
  add('offset', query.offset ?? undefined);
  for (const value of query.state ?? []) add('state', value);
  for (const value of query.category ?? []) add('category', value);
  for (const value of query.tag ?? []) add('tag', value);
  for (const value of query.tracker ?? []) add('tracker', value);
  for (const value of query.instance ?? []) add('instance', value);
  add('text', query.text ?? undefined);
  add('text_field', query.text_field ?? undefined);
  const text = params.toString();
  return get<TorrentListResponse>(`/api/torrents${text ? `?${text}` : ''}`, options);
}

/** `POST /api/torrents/actions` (spec section 15.3). */
export function actionTorrents(body: ActionRequest): Promise<ActionResponse> {
  return request<ActionResponse>('POST', '/api/torrents/actions', body);
}

/** `GET /api/torrents/instances` (spec section 15.6). */
export function listTorrentInstances(): Promise<InstanceDto[]> {
  return get<InstanceDto[]>('/api/torrents/instances');
}
