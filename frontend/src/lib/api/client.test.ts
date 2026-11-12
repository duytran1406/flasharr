import { afterEach, beforeEach, describe, expect, it, vi, type Mock } from 'vitest';

import {
  configureClient,
  del,
  get,
  patch,
  post,
  put,
  rearmSessionRedirect,
  resetClient,
} from './client';
import { ApiError } from './errors';
import type { HealthResponse } from './generated/HealthResponse';

type Call = { url: string; init: RequestInit };

function jsonResponse(status: number, body: unknown): Response {
  return new Response(JSON.stringify(body), {
    status,
    headers: { 'Content-Type': 'application/json' },
  });
}

function errorBody(code: string, message: string, details?: unknown) {
  return { error: details === undefined ? { code, message } : { code, message, details } };
}

let calls: Call[];
let replies: Array<Response | Error>;
let sessionRequired: Mock<() => void>;

beforeEach(() => {
  calls = [];
  replies = [];
  sessionRequired = vi.fn<() => void>();
  configureClient({
    fetch: async (input, init) => {
      calls.push({ url: String(input), init: init ?? {} });
      const reply = replies.shift();
      if (!reply) throw new Error('no scripted reply');
      if (reply instanceof Error) throw reply;
      return reply;
    },
    onSessionRequired: sessionRequired,
  });
});

afterEach(() => {
  resetClient();
});

describe('successful calls', () => {
  it('parses the JSON body with the requested type', async () => {
    const health: HealthResponse = {
      status: 'ok',
      version: '2.0.0',
      commit: 'abc',
      built_at: 'x',
    };
    replies.push(jsonResponse(200, health));
    const result = await get<HealthResponse>('/api/health');
    expect(result.commit).toBe('abc');
    expect(calls[0].url).toBe('/api/health');
    expect(calls[0].init.method).toBe('GET');
    expect(calls[0].init.credentials).toBe('same-origin');
    expect(calls[0].init.body).toBeUndefined();
  });

  it('sends JSON bodies and query strings, leaving out empty values', async () => {
    replies.push(jsonResponse(200, { ok: true }));
    await post(
      '/api/things',
      { name: 'a' },
      { query: { page: 2, q: 'x y', skip: undefined, none: null } },
    );
    expect(calls[0].url).toBe('/api/things?page=2&q=x+y');
    expect(calls[0].init.body).toBe('{"name":"a"}');
    const headers = calls[0].init.headers as Record<string, string>;
    expect(headers['Content-Type']).toBe('application/json');
    expect(headers.Accept).toBe('application/json');
  });

  it('uses the right verb for put, patch and del', async () => {
    replies.push(jsonResponse(200, {}), jsonResponse(200, {}), new Response(null, { status: 204 }));
    await put('/a', { x: 1 });
    await patch('/a', { x: 2 });
    const removed = await del('/a');
    expect(calls.map((call) => call.init.method)).toEqual(['PUT', 'PATCH', 'DELETE']);
    expect(removed).toBeUndefined();
  });

  it('treats an empty 200 body as no content', async () => {
    replies.push(new Response('', { status: 200 }));
    await expect(post('/a')).resolves.toBeUndefined();
  });
});

describe('errors', () => {
  it('turns the standard error body into an ApiError with code, message, details and status', async () => {
    const details = { fields: [{ field: 'port', message: 'too big' }] };
    replies.push(jsonResponse(422, errorBody('invalid', 'Settings rejected.', details)));
    const error = await put('/api/settings/general', {}).catch((e: unknown) => e);
    expect(error).toBeInstanceOf(ApiError);
    const apiError = error as ApiError;
    expect(apiError.code).toBe('invalid');
    expect(apiError.message).toBe('Settings rejected.');
    expect(apiError.status).toBe(422);
    expect(apiError.fields).toEqual([{ field: 'port', message: 'too big' }]);
  });

  it('falls back for a body that is not the standard shape, without copying it', async () => {
    replies.push(
      new Response('<html>Bad gateway secret-page</html>', {
        status: 502,
        statusText: 'Bad Gateway',
      }),
    );
    const error = (await get('/api/x').catch((e: unknown) => e)) as ApiError;
    expect(error.code).toBe('unexpected_response');
    expect(error.status).toBe(502);
    expect(error.message).toBe('The server answered HTTP 502 Bad Gateway.');
    expect(error.message).not.toContain('secret-page');
  });

  it('reports a 200 reply that is not JSON', async () => {
    replies.push(new Response('<html></html>', { status: 200 }));
    const error = (await get('/api/x').catch((e: unknown) => e)) as ApiError;
    expect(error.code).toBe('unexpected_response');
  });

  it('turns a network failure into network_error with status 0', async () => {
    replies.push(new TypeError('fetch failed'));
    const error = (await get('/api/x').catch((e: unknown) => e)) as ApiError;
    expect(error.code).toBe('network_error');
    expect(error.status).toBe(0);
  });

  it('lets an aborted request surface as an abort, not as a server error', async () => {
    replies.push(new DOMException('aborted', 'AbortError'));
    const error = await get('/api/x').catch((e: unknown) => e);
    expect(error).toBeInstanceOf(DOMException);
    expect((error as DOMException).name).toBe('AbortError');
  });
});

describe('session handling', () => {
  it('asks to log in once on session_required, however many calls fail', async () => {
    replies.push(
      jsonResponse(401, errorBody('session_required', 'Log in to continue.')),
      jsonResponse(401, errorBody('session_required', 'Log in to continue.')),
    );
    await get('/api/a').catch(() => undefined);
    await get('/api/b').catch(() => undefined);
    expect(sessionRequired).toHaveBeenCalledTimes(1);
  });

  it('does not ask to log in on auth_failed (refused credentials)', async () => {
    replies.push(jsonResponse(401, errorBody('auth_failed', 'Wrong password.')));
    const error = (await post('/api/auth/login', {}).catch((e: unknown) => e)) as ApiError;
    expect(error.code).toBe('auth_failed');
    expect(sessionRequired).not.toHaveBeenCalled();
  });

  it('can be re-armed after a new login', async () => {
    replies.push(
      jsonResponse(401, errorBody('session_required', 'x')),
      jsonResponse(401, errorBody('session_required', 'x')),
    );
    await get('/api/a').catch(() => undefined);
    rearmSessionRedirect();
    await get('/api/b').catch(() => undefined);
    expect(sessionRequired).toHaveBeenCalledTimes(2);
  });
});

describe('console', () => {
  it('writes nothing to the console, on success or failure (B-RT-07)', async () => {
    const spies = (['log', 'info', 'warn', 'error', 'debug'] as const).map((level) =>
      vi.spyOn(console, level).mockImplementation(() => undefined),
    );
    replies.push(
      jsonResponse(200, {}),
      jsonResponse(500, errorBody('failed', 'x')),
      new TypeError('down'),
    );
    await get('/a');
    await get('/b').catch(() => undefined);
    await get('/c').catch(() => undefined);
    for (const spy of spies) {
      expect(spy).not.toHaveBeenCalled();
      spy.mockRestore();
    }
  });
});
