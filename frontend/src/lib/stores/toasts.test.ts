import { get } from 'svelte/store';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { createToastStore } from './toasts';

afterEach(() => {
  vi.useRealTimers();
});

describe('createToastStore', () => {
  it('stays backward compatible with numeric and null durations', () => {
    vi.useFakeTimers();
    const store = createToastStore();

    const id1 = store.info('Quick info', 1000);
    const id2 = store.error('Sticky error', null);

    expect(get(store).map((t) => t.id)).toEqual([id1, id2]);
    expect(get(store.history).length).toBe(2);

    vi.advanceTimersByTime(1000);
    expect(get(store).map((t) => t.id)).toEqual([id2]);
    // History preserves removed/expired live toasts.
    expect(get(store.history).length).toBe(2);
  });

  it('stores title, details, actionLabel, and onClick in both active and history stores', () => {
    const store = createToastStore();
    const onClick = vi.fn();

    const id = store.success('3 releases ready', {
      title: 'Smart Search complete',
      details: 'Target: Dune\nReleases: 3',
      actionLabel: 'View results',
      duration: 9000,
      onClick,
    });

    const active = get(store)[0];
    expect(active.id).toBe(id);
    expect(active.title).toBe('Smart Search complete');
    expect(active.details).toBe('Target: Dune\nReleases: 3');
    expect(active.actionLabel).toBe('View results');
    expect(active.onClick).toBe(onClick);
    expect(active.duration).toBe(9000);

    const hist = get(store.history)[0];
    expect(hist.id).toBe(id);
    expect(hist.dismissed).toBe(false);
    expect(hist.read).toBe(false);
    expect(hist.onClick).toBe(onClick);
  });

  it('syncs update() patches to history and supports dismiss/restore/read/clear', () => {
    const store = createToastStore();
    const id1 = store.info('First');
    const id2 = store.warning('Second');

    // Newest first in history.
    expect(get(store.history).map((h) => h.id)).toEqual([id2, id1]);

    store.update(id1, { message: 'First updated', title: 'Updated title' });
    expect(get(store).find((t) => t.id === id1)?.message).toBe('First updated');
    expect(get(store.history).find((h) => h.id === id1)?.title).toBe('Updated title');

    store.dismissHistory(id2);
    expect(get(store.history).find((h) => h.id === id2)).toMatchObject({
      dismissed: true,
      read: true,
    });

    store.markRead(id1);
    expect(get(store.history).find((h) => h.id === id1)?.read).toBe(true);

    store.restoreHistory();
    expect(get(store.history).every((h) => !h.dismissed)).toBe(true);

    store.clearHistory();
    expect(get(store.history)).toEqual([]);
    // Live store stays independent until cleared/expired.
    expect(get(store).length).toBe(2);
  });

  it('markAllRead marks unread items and caps history at 50 entries', () => {
    const store = createToastStore();
    for (let i = 0; i < 60; i++) {
      store.info(`Toast ${i}`, null);
    }

    const hist = get(store.history);
    expect(hist.length).toBe(50);
    expect(hist[0].message).toBe('Toast 59');
    expect(hist.every((h) => !h.read)).toBe(true);

    store.markAllRead();
    expect(get(store.history).every((h) => h.read)).toBe(true);

    store.clear();
  });

  it('does not reset the auto-dismiss timer when update() omits duration', () => {
    vi.useFakeTimers();
    const store = createToastStore();

    const id = store.info('Started dubbing', { duration: 1000, status: 'Queued' });
    vi.advanceTimersByTime(600);
    store.update(id, { status: 'Demucs' });
    expect(get(store).find((t) => t.id === id)?.status).toBe('Demucs');

    vi.advanceTimersByTime(400);
    expect(get(store).find((t) => t.id === id)).toBeUndefined();
  });
});
