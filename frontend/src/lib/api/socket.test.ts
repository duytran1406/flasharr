import { describe, expect, it, vi } from 'vitest';

import type { EventItem } from './generated/EventItem';
import { RealtimeSocket, type TopicHandlers, type WebSocketLike } from './socket';

class FakeSocket implements WebSocketLike {
  readyState = 0;
  sent: unknown[] = [];
  closed = false;
  onopen: ((event: unknown) => void) | null = null;
  onmessage: ((event: { data: unknown }) => void) | null = null;
  onclose: ((event: unknown) => void) | null = null;
  onerror: ((event: unknown) => void) | null = null;

  send(data: string): void {
    this.sent.push(JSON.parse(data));
  }
  close(): void {
    this.closed = true;
    this.readyState = 3;
  }
  open(): void {
    this.readyState = 1;
    this.onopen?.({});
  }
  serverSends(message: unknown): void {
    this.onmessage?.({ data: JSON.stringify(message) });
  }
  drop(): void {
    this.readyState = 3;
    this.onclose?.({});
  }
}

function setup() {
  const sockets: FakeSocket[] = [];
  const timers: { id: number; callback: () => void; ms: number; cleared: boolean }[] = [];
  let nextId = 1;
  const realtime = new RealtimeSocket({
    url: () => 'ws://test/api/ws',
    createSocket: () => {
      const socket = new FakeSocket();
      sockets.push(socket);
      return socket;
    },
    setTimer: (callback, ms) => {
      const id = nextId++;
      timers.push({ id, callback, ms, cleared: false });
      return id;
    },
    clearTimer: (handle) => {
      const entry = timers.find((t) => t.id === handle);
      if (entry) entry.cleared = true;
    },
  });
  return { realtime, sockets, timers };
}

function handlers(): TopicHandlers & { events: EventItem[][]; resyncs: number } {
  const record = {
    events: [] as EventItem[][],
    resyncs: 0,
    onEvents(items: EventItem[]) {
      record.events.push(items);
    },
    onResync() {
      record.resyncs += 1;
    },
  };
  return record;
}

const item = (seq: number): EventItem => ({
  seq,
  event: { kind: 'settings_changed', section: `s${seq}` },
});

describe('RealtimeSocket', () => {
  it('opens on the first subscription and subscribes once per topic', () => {
    const { realtime, sockets } = setup();
    realtime.subscribe('settings', handlers());
    realtime.subscribe('settings', handlers());
    expect(sockets).toHaveLength(1);
    sockets[0].open();
    expect(sockets[0].sent).toEqual([{ type: 'subscribe', topic: 'settings' }]);
  });

  it('receives search events published before the first subscription', () => {
    const { realtime, sockets } = setup();
    const h = handlers();
    realtime.subscribe('search:s1', h);
    sockets[0].open();
    expect(sockets[0].sent).toEqual([{ type: 'subscribe', topic: 'search:s1', after: 0 }]);
    sockets[0].serverSends({ type: 'subscribed', topic: 'search:s1', latest: 2 });
    sockets[0].serverSends({
      type: 'events',
      topic: 'search:s1',
      latest: 2,
      items: [item(1), item(2)],
    });
    expect(h.events).toEqual([[item(1), item(2)]]);
  });

  it('delivers each event once to every handler and answers pings', () => {
    const { realtime, sockets } = setup();
    const a = handlers();
    const b = handlers();
    realtime.subscribe('settings', a);
    realtime.subscribe('settings', b);
    const socket = sockets[0];
    socket.open();
    socket.serverSends({ type: 'subscribed', topic: 'settings', latest: 4 });
    socket.serverSends({
      type: 'events',
      topic: 'settings',
      latest: 6,
      items: [item(4), item(5), item(6)],
    });
    socket.serverSends({ type: 'events', topic: 'settings', latest: 6, items: [item(6)] });
    expect(a.events).toEqual([[item(5), item(6)]]);
    expect(b.events).toEqual(a.events);
    socket.serverSends({ type: 'ping' });
    expect(socket.sent.at(-1)).toEqual({ type: 'pong' });
  });

  it('reconnects with capped backoff, never gives up, and resubscribes from the last sequence', () => {
    const { realtime, sockets, timers } = setup();
    realtime.subscribe('acquisition', handlers());
    sockets[0].open();
    sockets[0].serverSends({ type: 'subscribed', topic: 'acquisition', latest: 0 });
    sockets[0].serverSends({ type: 'events', topic: 'acquisition', latest: 7, items: [item(7)] });
    sockets[0].drop();
    for (let attempt = 1; attempt <= 12; attempt += 1) {
      timers.at(-1)?.callback();
      sockets.at(-1)?.drop();
    }
    const reconnectTimers = timers.filter((t) => t.ms !== 60_000);
    expect(reconnectTimers.map((t) => t.ms).slice(0, 7)).toEqual([
      1000, 2000, 4000, 8000, 16000, 30000, 30000,
    ]);
    expect(reconnectTimers.length).toBe(13);
    reconnectTimers.at(-1)?.callback();
    const last = sockets.at(-1)!;
    last.open();
    expect(last.sent).toEqual([{ type: 'subscribe', topic: 'acquisition', after: 7 }]);
  });

  it('closes a stale socket and schedules reconnect when the 60s watchdog fires', () => {
    const { realtime, sockets, timers } = setup();
    realtime.subscribe('dubbing', handlers());
    sockets[0].open();
    const watchdog = timers.find((t) => t.ms === 60_000 && !t.cleared);
    expect(watchdog).toBeDefined();
    watchdog?.callback();
    expect(sockets[0].closed).toBe(true);
    const reconnect = timers.find((t) => t.ms === 1_000);
    expect(reconnect).toBeDefined();
    reconnect?.callback();
    expect(sockets).toHaveLength(2);
    sockets[1].open();
    expect(sockets[1].sent).toEqual([{ type: 'subscribe', topic: 'dubbing' }]);
  });

  it('asks handlers to reload on resync and starts over from the server position', () => {
    const { realtime, sockets } = setup();
    const h = handlers();
    realtime.subscribe('settings', h);
    const socket = sockets[0];
    socket.open();
    socket.serverSends({ type: 'subscribed', topic: 'settings', latest: 10 });
    socket.serverSends({ type: 'resync', topic: 'settings' });
    expect(h.resyncs).toBe(1);
    socket.serverSends({ type: 'events', topic: 'settings', latest: 3, items: [item(3)] });
    expect(h.events).toEqual([[item(3)]]);
  });

  it('unsubscribes when the last handler leaves and closes the socket with no topics left', () => {
    const { realtime, sockets } = setup();
    const stopA = realtime.subscribe('settings', handlers());
    const stopB = realtime.subscribe('settings', handlers());
    sockets[0].open();
    stopA();
    stopA();
    expect(sockets[0].sent).toEqual([{ type: 'subscribe', topic: 'settings' }]);
    stopB();
    expect(sockets[0].sent.at(-1)).toEqual({ type: 'unsubscribe', topic: 'settings' });
    expect(sockets[0].closed).toBe(true);
  });

  it('ignores malformed frames and writes nothing to the console', () => {
    const spies = (['log', 'info', 'warn', 'error', 'debug'] as const).map((level) =>
      vi.spyOn(console, level).mockImplementation(() => {}),
    );
    const { realtime, sockets } = setup();
    realtime.subscribe('settings', handlers());
    sockets[0].open();
    sockets[0].onmessage?.({ data: 'not json' });
    sockets[0].serverSends({ type: 'error', message: 'unknown topic' });
    sockets[0].drop();
    for (const spy of spies) expect(spy).not.toHaveBeenCalled();
    for (const spy of spies) spy.mockRestore();
  });
});
