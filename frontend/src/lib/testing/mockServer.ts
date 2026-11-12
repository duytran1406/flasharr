/**
 * A fake `fetch` for store tests: answers by "METHOD path" and records every call.
 * Unknown requests answer 404 in the standard error shape, so a test notices a
 * request to an endpoint the server does not have.
 */

export interface RecordedCall {
  method: string;
  path: string;
  body: unknown;
}

export type Reply = { status: number; body?: unknown };
export type Handler = (body: unknown) => Reply;

export function json(status: number, body?: unknown): Reply {
  return { status, body };
}

export function apiError(status: number, code: string, message = code): Reply {
  return { status, body: { error: { code, message } } };
}

export function mockServer(routes: Record<string, Handler | Reply>) {
  const calls: RecordedCall[] = [];
  const fetch = async (input: RequestInfo | URL, init?: RequestInit): Promise<Response> => {
    const url = new URL(String(input), 'http://flasharr.test');
    const method = (init?.method ?? 'GET').toUpperCase();
    const body = typeof init?.body === 'string' ? JSON.parse(init.body) : undefined;
    calls.push({ method, path: url.pathname, body });
    const route = routes[`${method} ${url.pathname}`];
    const reply: Reply =
      route === undefined
        ? apiError(404, 'not_found')
        : typeof route === 'function'
          ? route(body)
          : route;
    const text = reply.body === undefined ? null : JSON.stringify(reply.body);
    return new Response(text, {
      status: reply.status,
      headers: { 'Content-Type': 'application/json' },
    });
  };
  return { fetch: fetch as typeof globalThis.fetch, calls };
}
