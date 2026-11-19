/**
 * Pure reducer for the acquisitions list: applies WebSocket events of the
 * `acquisition` topic to a page of rows, with no Svelte and no network
 * (ARCHITECTURE section 8).
 *
 * Rules:
 * - `acquisition_changed` merges state and progress into the row; progress never
 *   decreases (ACCEPTANCE B-RT-13).
 * - An event for an id the page does not hold is reported as `unknownIds`, so the
 *   store can fetch that one row: it is never inserted half-formed.
 * - `acquisition_removed` drops the row (B-RT-04).
 * - `resync` is handled by the store, not here: it reloads the page.
 */

import type { AcquisitionDto } from '$lib/api/generated/AcquisitionDto';
import type { EventItem } from '$lib/api/generated/EventItem';

export interface AcquisitionListState {
  rows: AcquisitionDto[];
}

export interface ApplyResult {
  state: AcquisitionListState;
  /** Ids whose events arrived for rows the page does not hold. */
  unknownIds: string[];
}

const empty: ApplyResult = { state: { rows: [] }, unknownIds: [] };

/** Applies one batch of events, oldest first, and returns the next state. */
export function applyEvents(
  current: AcquisitionListState,
  items: EventItem[],
): ApplyResult {
  if (items.length === 0) return { state: current, unknownIds: [] };
  let rows = current.rows;
  const unknownIds: string[] = [];
  for (const item of items) {
    const event = item.event;
    if (event.kind === 'acquisition_changed') {
      const index = rows.findIndex((row) => row.id === event.id);
      if (index === -1) {
        unknownIds.push(event.id);
        continue;
      }
      const merged = mergeChanged(rows[index], event);
      rows = [...rows];
      rows[index] = merged;
    } else if (event.kind === 'acquisition_removed') {
      rows = rows.filter((row) => row.id !== event.id);
    }
  }
  return { state: { rows }, unknownIds };
}

/** One row under one `acquisition_changed` event. */
function mergeChanged(
  row: AcquisitionDto,
  event: Extract<EventItem['event'], { kind: 'acquisition_changed' }>,
): AcquisitionDto {
  const progress = mergeProgress(row.progress, event.progress);
  return {
    ...row, state: event.state, progress,
    step_index: event.step_index,
    step_total: event.step_total,
    fallback_reason: event.fallback_reason,
  };
}

/** One row's progress under one event: never decreasing (B-RT-13). */
function mergeProgress(
  row: AcquisitionDto['progress'],
  event: Extract<EventItem['event'], { kind: 'acquisition_changed' }>['progress'],
): AcquisitionDto['progress'] {
  if (!event) return null;
  if (!row) {
    return event.total_bytes !== null
      ? { ...event, percent: percentOf(event.done_bytes, event.total_bytes) }
      : { ...event, percent: null };
  }
  const done_bytes = Math.max(event.done_bytes, row.done_bytes);
  return {
    done_bytes,
    total_bytes: event.total_bytes,
    bytes_per_sec: event.bytes_per_sec,
    percent: event.total_bytes !== null ? percentOf(done_bytes, event.total_bytes) : null,
  };
}

function percentOf(done: number, total: number): number | null {
  if (total <= 0) return null;
  const ratio = Math.min(done / total, 1) * 100;
  return Math.round(ratio * 10) / 10;
}

/** The rows the events touched, for tests. */
export function idsOf(state: AcquisitionListState): string[] {
  return state.rows.map((row) => row.id);
}

/** A state with no rows; the store starts from this. */
export function initialListState(): AcquisitionListState {
  return empty.state;
}
