/**
 * The realtime feed client: one WebSocket per tab (ARCHITECTURE section 8, adr/0003).
 *
 * - Subscriptions are reference-counted per topic; the socket opens with the first
 *   subscription and closes when the last one goes.
 * - After a disconnect it reconnects with capped exponential backoff and never gives
 *   up (ACCEPTANCE B-RT-08), then resubscribes with the last sequence number seen
 *   per topic so the server can replay what was missed.
 * - A `resync` from the server means events were lost: each handler of that topic
 *   reloads its data over HTTP once.
 * - Nothing is written to the console (B-RT-07).
 */

import type { ClientMessage } from './generated/ClientMessage';
import type { EventItem } from './generated/EventItem';
import type { ServerMessage } from './generated/ServerMessage';
import type { TorrentListQuery } from './generated/TorrentListQuery';
import type { ViewFrameDto } from './generated/ViewFrameDto';

/** What a subscriber of one topic is told. */
export interface TopicHandlers {
  /** New events, oldest first, never one already delivered. */
  onEvents(items: EventItem[]): void;
  /** Events were lost: reload this topic's data over HTTP. */
  onResync(): void;
}

/** What a registered torrent list view is told (spec section 16). */
export interface ViewHandlers {
  /** One delta frame for this view's window. */
  onFrame(frame: ViewFrameDto): void;
  /** The view's events were lost: reload the window over HTTP once. */
  onResync(): void;
}

interface ViewState {
  query: TorrentListQuery;
  seq: number;
  handlers: ViewHandlers;
}

/** The parts of a browser WebSocket this client uses. Tests provide a fake. */
export interface WebSocketLike {
  readonly readyState: number;
  send(data: string): void;
  close(code?: number): void;
  onopen: ((event: unknown) => void) | null;
  onmessage: ((event: { data: unknown }) => void) | null;
  onclose: ((event: unknown) => void) | null;
  onerror: ((event: unknown) => void) | null;
}

export type SocketStatus = 'idle' | 'connecting' | 'open' | 'waiting';

export interface SocketOptions {
  url: () => string;
  createSocket: (url: string) => WebSocketLike;
  /** First reconnect delay; doubles up to `maxDelayMs`. */
  initialDelayMs: number;
  maxDelayMs: number;
  setTimer: (callback: () => void, ms: number) => unknown;
  clearTimer: (handle: unknown) => void;
  onStatus: (status: SocketStatus) => void;
}

const OPEN = 1;

interface TopicState {
  handlers: Set<TopicHandlers>;
  /** Highest sequence number delivered; undefined until the server says where it stands. */
  lastSeq: number | undefined;
}

function defaultUrl(): string {
  const scheme = window.location.protocol === 'https:' ? 'wss' : 'ws';
  return `${scheme}://${window.location.host}/api/ws`;
}

const defaultOptions: SocketOptions = {
  url: defaultUrl,
  createSocket: (url) => new WebSocket(url) as unknown as WebSocketLike,
  initialDelayMs: 1_000,
  maxDelayMs: 30_000,
  setTimer: (callback, ms) => setTimeout(callback, ms),
  clearTimer: (handle) => clearTimeout(handle as ReturnType<typeof setTimeout>),
  onStatus: () => {},
};

export class RealtimeSocket {
  private readonly options: SocketOptions;
  private readonly topics = new Map<string, TopicState>();
  private readonly views = new Map<string, ViewState>();
  private socket: WebSocketLike | null = null;
  private timer: unknown = null;
  private delayMs: number;

  constructor(options: Partial<SocketOptions> = {}) {
    this.options = { ...defaultOptions, ...options };
    this.delayMs = this.options.initialDelayMs;
  }

  /** Starts receiving a topic. Call the returned function to stop. */
  subscribe(topic: string, handlers: TopicHandlers): () => void {
    let state = this.topics.get(topic);
    if (!state) {
      // Search sessions can publish before POST returns; replay from their start.
      state = { handlers: new Set(), lastSeq: topic.startsWith('search:') ? 0 : undefined };
      this.topics.set(topic, state);
      this.sendSubscribe(topic, state);
    }
    state.handlers.add(handlers);
    this.ensureConnected();
    let active = true;
    return () => {
      if (!active) return;
      active = false;
      this.release(topic, handlers);
    };
  }

  /**
   * Registers a filtered window on a `torrent:<instance>` topic (spec §16).
   * Call `updateView` when the query changes; `closeView` to stop.
   */
  openView(topic: string, query: TorrentListQuery, handlers: ViewHandlers): void {
    const state: ViewState = { query, seq: 0, handlers };
    this.views.set(topic, state);
    this.sendView(topic, state);
    this.ensureConnected();
  }

  /** Replaces the query for an open view. The server resets the window. */
  updateView(topic: string, query: TorrentListQuery): void {
    const state = this.views.get(topic);
    if (!state) return;
    state.query = query;
    state.seq += 1;
    this.sendView(topic, state);
  }

  /** Drops a view and sends unview. No-op if not open. */
  closeView(topic: string): void {
    if (!this.views.delete(topic)) return;
    this.send({ type: 'unview', topic });
    if (this.topics.size === 0 && this.views.size === 0) this.shutDown();
  }

  private release(topic: string, handlers: TopicHandlers): void {
    const state = this.topics.get(topic);
    if (!state) return;
    state.handlers.delete(handlers);
    if (state.handlers.size > 0) return;
    this.topics.delete(topic);
    this.send({ type: 'unsubscribe', topic });
    if (this.topics.size === 0 && this.views.size === 0) this.shutDown();
  }

  private ensureConnected(): void {
    if (this.socket || this.timer !== null) return;
    this.connect();
  }

  private connect(): void {
    this.options.onStatus('connecting');
    const socket = this.options.createSocket(this.options.url());
    this.socket = socket;
    socket.onopen = () => {
      this.delayMs = this.options.initialDelayMs;
      this.options.onStatus('open');
      for (const [topic, state] of this.topics) this.sendSubscribe(topic, state);
      // The server forgets views across connections: re-register each one.
      for (const [topic, state] of this.views) this.sendView(topic, state);
    };
    socket.onmessage = (event) => this.receive(event.data);
    socket.onerror = () => {};
    socket.onclose = () => {
      if (this.socket !== socket) return;
      this.socket = null;
      if (this.topics.size > 0 || this.views.size > 0) this.scheduleReconnect();
      else this.options.onStatus('idle');
    };
  }

  private scheduleReconnect(): void {
    this.options.onStatus('waiting');
    const delay = this.delayMs;
    this.delayMs = Math.min(this.delayMs * 2, this.options.maxDelayMs);
    this.timer = this.options.setTimer(() => {
      this.timer = null;
      if (this.topics.size > 0 || this.views.size > 0) this.connect();
    }, delay);
  }

  private shutDown(): void {
    if (this.timer !== null) {
      this.options.clearTimer(this.timer);
      this.timer = null;
    }
    const socket = this.socket;
    this.socket = null;
    socket?.close(1000);
    this.delayMs = this.options.initialDelayMs;
    this.options.onStatus('idle');
  }

  private sendSubscribe(topic: string, state: TopicState): void {
    const message: ClientMessage =
      state.lastSeq === undefined
        ? { type: 'subscribe', topic }
        : { type: 'subscribe', topic, after: state.lastSeq };
    this.send(message);
  }

  private send(message: ClientMessage): void {
    if (this.socket?.readyState === OPEN) this.socket.send(JSON.stringify(message));
  }

  private receive(data: unknown): void {
    let message: ServerMessage;
    try {
      message = JSON.parse(String(data)) as ServerMessage;
    } catch {
      return;
    }
    switch (message.type) {
      case 'ping':
        this.send({ type: 'pong' });
        return;
      case 'subscribed':
        this.onSubscribed(message.topic, message.latest);
        return;
      case 'events':
        this.onEvents(message.topic, message.items, message.latest);
        return;
      case 'torrent_view':
        this.onViewFrame(message.topic, message.data);
        return;
      case 'resync':
        this.onResync(message.topic);
        return;
      default:
        return;
    }
  }

  private onSubscribed(topic: string, latest: number): void {
    const state = this.topics.get(topic);
    if (state && state.lastSeq === undefined) state.lastSeq = latest;
  }

  private onEvents(topic: string, items: EventItem[], latest: number): void {
    const state = this.topics.get(topic);
    if (!state) return;
    const after = state.lastSeq ?? 0;
    const fresh = items.filter((item) => item.seq > after);
    state.lastSeq = Math.max(after, latest);
    if (fresh.length === 0) return;
    for (const handlers of [...state.handlers]) handlers.onEvents(fresh);
  }

  private onResync(topic: string): void {
    const view = this.views.get(topic);
    if (view) {
      view.handlers.onResync();
      return;
    }
    const state = this.topics.get(topic);
    if (!state) return;
    state.lastSeq = undefined;
    for (const handlers of [...state.handlers]) handlers.onResync();
  }

  private sendView(topic: string, state: ViewState): void {
    this.send({ type: 'view', topic, query: state.query, seq: state.seq });
  }

  private onViewFrame(topic: string, frame: ViewFrameDto): void {
    this.views.get(topic)?.handlers.onFrame(frame);
  }
}

let shared: RealtimeSocket | null = null;

/** The tab's one socket, created on first use. */
export function realtime(): RealtimeSocket {
  shared ??= new RealtimeSocket();
  return shared;
}
