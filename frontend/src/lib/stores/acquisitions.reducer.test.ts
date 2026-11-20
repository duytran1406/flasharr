import { describe, expect, it } from 'vitest';
import type { AcquisitionDto } from '$lib/api/generated/AcquisitionDto';
import type { EventItem } from '$lib/api/generated/EventItem';
import { applyEvents, initialListState } from './acquisitions.reducer';

function row(overrides: Partial<AcquisitionDto> = {}): AcquisitionDto {
  return {
    id: 'a1',
    origin: 'ui',
    title: 'Movie.mkv',
    state: 'downloading',
    source: { kind: 'hosted_file', display: 'https://host.example/…' },
    progress: { done_bytes: 100, total_bytes: 1000, bytes_per_sec: 50, percent: 10 },
    files: [{ name: 'movie.mkv', size_bytes: 1000, placed_path: null }],
    error: null,
    created_at: 1,
    updated_at: 1,
    step_index: 0,
    step_total: 1,
    fallback_reason: null,
    batch_id: null,
    batch_name: null,
    ...overrides,
  };
}

function item(id: string, kind: string, extra: Record<string, unknown> = {}): EventItem {
  return { seq: 1, event: { kind, id, step_index: 0, step_total: 1, fallback_reason: null, ...extra } } as unknown as EventItem;
}

describe('acquisitions reducer', () => {
  it('merges a changed event into the row', () => {
    const state = { rows: [row()] };
    const result = applyEvents(state, [
      item('a1', 'acquisition_changed', { state: 'completed', progress: null }),
    ]);
    expect(result.state.rows[0].state).toBe('completed');
    expect(result.state.rows[0].progress).toBeNull();
    expect(result.unknownIds).toEqual([]);
  });

  it('updates the step and fallback note without reloading (A-M4-4)', () => {
    const result = applyEvents({ rows: [row({ step_total: 2 })] }, [
      item('a1', 'acquisition_changed', {
        state: 'downloading', progress: null,
        step_index: 1, step_total: 2, fallback_reason: 'Cache unavailable',
      }),
    ]);
    expect(result.state.rows[0]).toMatchObject({
      step_index: 1, step_total: 2, fallback_reason: 'Cache unavailable',
    });
  });

  it('progress never decreases (B-RT-13)', () => {
    const state = { rows: [row({ progress: { done_bytes: 500, total_bytes: 1000, bytes_per_sec: 1, percent: 50 } })] };
    const result = applyEvents(state, [
      item('a1', 'acquisition_changed', {
        state: 'downloading',
        progress: { done_bytes: 300, total_bytes: 1000, bytes_per_sec: 1, percent: 30 },
      }),
    ]);
    expect(result.state.rows[0].progress?.done_bytes).toBe(500);
  });

  it('a removed event drops the row without a reload (B-RT-04)', () => {
    const state = { rows: [row(), row({ id: 'a2' })] };
    const result = applyEvents(state, [item('a1', 'acquisition_removed')]);
    expect(result.state.rows.map((r) => r.id)).toEqual(['a2']);
  });

  it('an event for an unknown id is reported, not dropped silently', () => {
    const state = { rows: [row()] };
    const result = applyEvents(state, [item('zz', 'acquisition_changed', { state: 'paused', progress: null })]);
    expect(result.unknownIds).toEqual(['zz']);
    expect(result.state.rows).toHaveLength(1);
  });

  it('removing an id the page does not hold is a no-op', () => {
    const state = { rows: [row()] };
    const result = applyEvents(state, [item('zz', 'acquisition_removed')]);
    expect(result.state.rows).toHaveLength(1);
    expect(result.unknownIds).toEqual([]);
  });

  it('empty events return the same state', () => {
    const state = { rows: [row()] };
    const result = applyEvents(state, []);
    expect(result.state).toBe(state);
  });

  it('the initial state has no rows', () => {
    expect(initialListState().rows).toEqual([]);
  });
});
