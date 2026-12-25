import { writable } from 'svelte/store';

export type ToastType = 'success' | 'error' | 'info' | 'warning';

export interface ToastOptions {
  /** Auto-dismiss delay in ms; `null` keeps the toast until removed/updated. */
  duration?: number | null;
  /** Optional concise heading shown above the message. */
  title?: string;
  /** Optional expandable technical detail/log text shown inside the notification center. */
  details?: string;
  /** Label for the clickable action button when `onClick` or `href` is provided. */
  actionLabel?: string;
  /** Optional navigation href rendered as a link inside the notification center. */
  href?: string;
  /** Optional concise status pill (for example "Running", "Awaiting Approval"). */
  status?: string;
  /** Callback invoked when the user activates the notification. */
  onClick?: () => void;
}

export interface Toast {
  id: string;
  type: ToastType;
  message: string;
  /** Auto-dismiss delay in ms; `null` keeps the toast until removed/updated. */
  duration: number | null;
  /** HH:MM:SS (24h) at creation time */
  timestamp: string;
  title?: string;
  details?: string;
  actionLabel?: string;
  href?: string;
  status?: string;
  onClick?: () => void;
}

export interface ToastHistoryItem extends Toast {
  dismissed: boolean;
  read: boolean;
}

/** Fields of an existing toast that can be patched with `toasts.update()`. */
export type ToastPatch = Partial<Omit<Toast, 'id'>>;

const MAX_HISTORY = 50;

function normalizeOptions(durationOrOptions?: number | null | ToastOptions): ToastOptions {
  if (durationOrOptions === null) return { duration: null };
  if (typeof durationOrOptions === 'number') return { duration: durationOrOptions };
  if (durationOrOptions && typeof durationOrOptions === 'object') return durationOrOptions;
  return {};
}

export function createToastStore() {
  const { subscribe, update: updateStore } = writable<Toast[]>([]);
  const historyStore = writable<ToastHistoryItem[]>([]);
  const timers = new Map<string, ReturnType<typeof setTimeout>>();

  function scheduleRemoval(id: string, duration: number) {
    const existing = timers.get(id);
    if (existing) clearTimeout(existing);
    timers.set(
      id,
      setTimeout(() => remove(id), duration),
    );
  }

  function add(
    type: ToastType,
    message: string,
    durationOrOptions?: number | null | ToastOptions,
  ): string {
    const opts = normalizeOptions(durationOrOptions);
    const duration = opts.duration === undefined ? 5000 : opts.duration;
    const id = Math.random().toString(36).substring(2, 11);
    const timestamp = new Date().toLocaleTimeString('en-US', {
      hour12: false,
      hour: '2-digit',
      minute: '2-digit',
      second: '2-digit',
    });

    const toast: Toast = {
      id,
      type,
      message,
      duration,
      timestamp,
      ...(opts.title !== undefined ? { title: opts.title } : {}),
      ...(opts.details !== undefined ? { details: opts.details } : {}),
      ...(opts.actionLabel !== undefined ? { actionLabel: opts.actionLabel } : {}),
      ...(opts.href !== undefined ? { href: opts.href } : {}),
      ...(opts.status !== undefined ? { status: opts.status } : {}),
      ...(opts.onClick !== undefined ? { onClick: opts.onClick } : {}),
    };
    updateStore((list) => [...list, toast]);
    historyStore.update((list) => [{ ...toast, dismissed: false, read: false }, ...list].slice(0, MAX_HISTORY));

    if (duration !== null) scheduleRemoval(id, duration);
    return id;
  }

  function update(id: string, patch: ToastPatch) {
    const hasDurationPatch = 'duration' in patch && patch.duration !== undefined;
    let nextDuration: number | null | undefined;
    updateStore((list) =>
      list.map((toast) => {
        if (toast.id !== id) return toast;
        const next = { ...toast, ...patch };
        if (hasDurationPatch) {
          nextDuration = next.duration;
        }
        return next;
      }),
    );
    historyStore.update((list) =>
      list.map((item) => (item.id === id ? { ...item, ...patch } : item)),
    );

    if (hasDurationPatch) {
      if (nextDuration === null) {
        const timer = timers.get(id);
        if (timer) clearTimeout(timer);
        timers.delete(id);
      } else if (nextDuration !== undefined) {
        scheduleRemoval(id, nextDuration);
      }
    }
  }

  function remove(id: string) {
    const timer = timers.get(id);
    if (timer) clearTimeout(timer);
    timers.delete(id);
    updateStore((list) => list.filter((t) => t.id !== id));
  }

  function clear() {
    for (const timer of timers.values()) clearTimeout(timer);
    timers.clear();
    updateStore(() => []);
  }

  function dismissHistory(id: string) {
    historyStore.update((list) =>
      list.map((item) => (item.id === id ? { ...item, dismissed: true, read: true } : item)),
    );
  }

  function restoreHistory() {
    historyStore.update((list) => list.map((item) => ({ ...item, dismissed: false })));
  }

  function markRead(id: string) {
    historyStore.update((list) =>
      list.map((item) => (item.id === id ? { ...item, read: true } : item)),
    );
  }

  function markAllRead() {
    historyStore.update((list) =>
      list.some((item) => !item.read) ? list.map((item) => (item.read ? item : { ...item, read: true })) : list,
    );
  }

  function clearHistory() {
    historyStore.set([]);
  }

  return {
    subscribe,
    history: { subscribe: historyStore.subscribe },
    success: (msg: string, durationOrOptions?: number | null | ToastOptions) =>
      add('success', msg, durationOrOptions),
    error: (msg: string, durationOrOptions?: number | null | ToastOptions) =>
      add('error', msg, durationOrOptions),
    info: (msg: string, durationOrOptions?: number | null | ToastOptions) =>
      add('info', msg, durationOrOptions),
    warning: (msg: string, durationOrOptions?: number | null | ToastOptions) =>
      add('warning', msg, durationOrOptions),
    update,
    remove,
    clear,
    dismissHistory,
    restoreHistory,
    markRead,
    markAllRead,
    clearHistory,
  };
}

export const toasts = createToastStore();
