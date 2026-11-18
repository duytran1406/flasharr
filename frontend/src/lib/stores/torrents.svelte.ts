/**
 * Torrent manager store (M6-5, spec sections 5, 6, 7, 11, 15, 16).
 *
 * Holds the query state, one page of rows, facets, total, selection and the
 * "all matching" flag. Loading is a single `GET /api/torrents`; after that,
 * live deltas land through `applyFrame()` (wired later in M6-5-part-B via
 * the `torrent:<instance>` websocket topic). No polling (ACCEPTANCE B-RT-09).
 */

import {
	actionTorrents,
	listTorrents,
	listTorrentInstances
} from '$lib/api/client';
import { realtime, type ViewHandlers } from '$lib/api/socket';
import type { ActionRequest } from '$lib/api/generated/ActionRequest';
import type { ActionResponse } from '$lib/api/generated/ActionResponse';
import type { FacetsDto } from '$lib/api/generated/FacetsDto';
import type { InstanceDto } from '$lib/api/generated/InstanceDto';
import type { TorrentListQuery } from '$lib/api/generated/TorrentListQuery';
import type { TorrentRowDto } from '$lib/api/generated/TorrentRowDto';
import type { ViewFrameDto } from '$lib/api/generated/ViewFrameDto';
import { toasts } from '$lib/stores/toasts';
import {
	applyFrame as reduceFrame,
	clearSelection as reduceClear,
	initialState,
	rangeSelect as reduceRange,
	selectAllMatching as reduceAllMatching,
	selectAllVisible as reduceAllVisible,
	toggleSelect as reduceToggle,
	type TorrentFrame,
	type TorrentListState
} from './torrents.reducer';

export const DEFAULT_SORT = 'added_on';
export const DEFAULT_ORDER = 'desc';
export const DEFAULT_LIMIT = 50;

/** Subset of `TorrentListQuery` the UI mutates. */
export interface TorrentQuery {
	sort: string;
	order: 'asc' | 'desc';
	limit: number;
	offset: number;
	states: string[];
	categories: string[];
	tags: string[];
	trackers: string[];
	instances: string[];
	text: string;
	text_field: 'name' | 'save_path' | 'hash' | 'hash_v2';
}

function defaultQuery(): TorrentQuery {
	return {
		sort: DEFAULT_SORT,
		order: DEFAULT_ORDER,
		limit: DEFAULT_LIMIT,
		offset: 0,
		states: [],
		categories: [],
		tags: [],
		trackers: [],
		instances: [],
		text: '',
		text_field: 'name'
	};
}

/** Bulk action names the backend accepts (spec section 15.3). */
export type TorrentAction =
	| 'pause'
	| 'resume'
	| 'delete'
	| 'recheck'
	| 'set_category'
	| 'set_tags';

export interface ActOptions {
	delete_files?: boolean;
	category?: string;
	tags?: string[];
}

class TorrentsStore {
	query = $state<TorrentQuery>(defaultQuery());
	rows = $state<TorrentRowDto[]>([]);
	facets = $state<FacetsDto | null>(null);
	total = $state<number | null>(null);
	instances = $state<InstanceDto[]>([]);
	selected = $state<Set<string>>(new Set());
	allMatching = $state(false);
	loading = $state(false);
	error = $state<string | null>(null);
	busy = $state(false);
	/** Non-null while a live view is registered on `torrent:<instance>`. */
	liveTopic = $state<string | null>(null);

	/** True when more than one qBittorrent instance is configured. */
	multiInstance = $derived(this.instances.length > 1);

	/** `state.rows` decorated with the selection flag, for the table. */
	selectionOf = (key: string): boolean =>
		this.allMatching || this.selected.has(key);

	/** Load the current window from the server. */
	async load(): Promise<void> {
		this.loading = true;
		this.error = null;
		try {
			const response = await listTorrents(toWireQuery(this.query));
			this.rows = response.items;
			this.facets = response.facets;
			this.total = response.total;
		} catch (err) {
			this.error = err instanceof Error ? err.message : String(err);
		} finally {
			this.loading = false;
		}
	}

	/** Load the instance list once for the sidebar and column auto-show. */
	async loadInstances(): Promise<void> {
		try {
			this.instances = await listTorrentInstances();
		} catch {
			// Not fatal: the sidebar just renders empty.
		}
	}

	/** Apply a websocket frame (spec section 16.1). */
	applyFrame(frame: TorrentFrame): void {
		const next: TorrentListState = reduceFrame(
			{
				rows: this.rows,
				facets: this.facets,
				total: this.total,
				selected: this.selected,
				allMatching: this.allMatching
			},
			frame
		);
		this.rows = next.rows;
		this.facets = next.facets;
		this.total = next.total;
		this.selected = next.selected;
		this.allMatching = next.allMatching;
	}

	// ----- Live view ---------------------------------------------------------

	/**
	 * Registers a live filtered window on `torrent:<instanceId>` (spec §11, §16).
	 * After the first HTTP load, deltas arrive as `torrent_view` frames until
	 * `stopLive()`. No polling.
	 */
	connectLive(instanceId: string): void {
		if (!instanceId) return;
		const topic = `torrent:${instanceId}`;
		if (this.liveTopic === topic) return;
		this.stopLive();
		this.liveTopic = topic;
		const handlers: ViewHandlers = {
			onFrame: (frame: ViewFrameDto) => this.applyFrame(toTorrentFrame(frame)),
			onResync: () => void this.load()
		};
		realtime().openView(topic, toWireQuery(this.query), handlers);
	}

	/** Drops the live view. Idempotent. */
	stopLive(): void {
		if (!this.liveTopic) return;
		realtime().closeView(this.liveTopic);
		this.liveTopic = null;
	}

	/** Re-registers the window with the current query (no socket reopen). */
	private pushView(): void {
		if (!this.liveTopic) return;
		realtime().updateView(this.liveTopic, toWireQuery(this.query));
	}

	// ----- Query mutations ---------------------------------------------------

	/** Replace one facet of the query and reload from offset 0. */
	async setQuery(patch: Partial<TorrentQuery>): Promise<void> {
		this.query = { ...this.query, ...patch, offset: 0 };
		await this.reloadOrPush();
	}

	setSort(key: string): void {
		if (this.query.sort === key) {
			this.query = { ...this.query, order: this.query.order === 'asc' ? 'desc' : 'asc' };
		} else {
			this.query = { ...this.query, sort: key, order: 'desc', offset: 0 };
		}
		void this.reloadOrPush();
	}

	nextPage(): void {
		if (this.total === null) return;
		const next = this.query.offset + this.query.limit;
		if (next >= this.total) return;
		this.query = { ...this.query, offset: next };
		void this.reloadOrPush();
	}

	prevPage(): void {
		const next = Math.max(0, this.query.offset - this.query.limit);
		if (next === this.query.offset) return;
		this.query = { ...this.query, offset: next };
		void this.reloadOrPush();
	}

	/**
	 * When live, only re-send the view (server pushes `reset: true` frame).
	 * Otherwise, fall back to HTTP load.
	 */
	private async reloadOrPush(): Promise<void> {
		if (this.liveTopic) {
			this.pushView();
		} else {
			await this.load();
		}
	}

	toggleFacet(kind: FacetKind, value: string): void {
		const current = this.query[kind].slice();
		const idx = current.indexOf(value);
		if (idx === -1) current.push(value);
		else current.splice(idx, 1);
		void this.setQuery({ [kind]: current } as Partial<TorrentQuery>);
	}

	// ----- Selection ---------------------------------------------------------

	toggle(key: string): void {
		const next = reduceToggle(stateSnapshot(this), key);
		this.selected = next.selected;
		this.allMatching = next.allMatching;
	}

	range(fromKey: string, toKey: string): void {
		const next = reduceRange(stateSnapshot(this), fromKey, toKey);
		this.selected = next.selected;
		this.allMatching = next.allMatching;
	}

	selectAllVisible(): void {
		const next = reduceAllVisible(stateSnapshot(this));
		this.selected = next.selected;
		this.allMatching = next.allMatching;
	}

	selectAllMatching(): void {
		const next = reduceAllMatching(stateSnapshot(this));
		this.selected = next.selected;
		this.allMatching = next.allMatching;
	}

	clearSelection(): void {
		const next = reduceClear(stateSnapshot(this));
		this.selected = next.selected;
		this.allMatching = next.allMatching;
	}

	// ----- Actions -----------------------------------------------------------

	async act(action: TorrentAction, opts: ActOptions = {}): Promise<ActionResponse | null> {
		const hasSelection = this.allMatching || this.selected.size > 0;
		if (!hasSelection) {
			toasts.error('Select one or more torrents first.');
			return null;
		}
		const body: ActionRequest = {
			action,
			hashes: this.allMatching ? null : Array.from(this.selected),
			filter: this.allMatching ? toWireQuery(this.query) : null,
			delete_files: opts.delete_files ?? null,
			category: opts.category ?? null,
			tags: opts.tags ?? null
		};
		this.busy = true;
		try {
			const response = await actionTorrents(body);
			toastAction(action, response);
			// Server pokes the sync; reload the current window so the UI catches
			// the change before the next delta frame.
			await this.load();
			return response;
		} catch (err) {
			toasts.error(err instanceof Error ? err.message : String(err));
			return null;
		} finally {
			this.busy = false;
		}
	}
}

export const torrents = new TorrentsStore();

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

export type FacetKind = 'states' | 'categories' | 'tags' | 'trackers' | 'instances';

function stateSnapshot(store: TorrentsStore): TorrentListState {
	return {
		rows: store.rows,
		facets: store.facets,
		total: store.total,
		selected: store.selected,
		allMatching: store.allMatching
	};
}

function toWireQuery(q: TorrentQuery): TorrentListQuery {
	return {
		sort: q.sort,
		order: q.order,
		limit: q.limit,
		offset: q.offset,
		state: q.states,
		category: q.categories,
		tag: q.tags,
		tracker: q.trackers,
		instance: q.instances,
		text: q.text || null,
		text_field: q.text_field === 'name' ? null : q.text_field
	};
}

/** `torrent_view` payload → reducer frame (spec §16.1). */
function toTorrentFrame(frame: ViewFrameDto): TorrentFrame {
	return {
		changed: frame.changed,
		removed: frame.removed,
		facets: frame.facets ?? null,
		total: frame.total ?? null,
		reset: frame.reset
	};
}

const ACTION_LABELS: Record<TorrentAction, string> = {
	pause: 'Paused',
	resume: 'Resumed',
	delete: 'Deleted',
	recheck: 'Rechecking',
	set_category: 'Set category on',
	set_tags: 'Set tags on'
};

function toastAction(action: TorrentAction, response: ActionResponse): void {
	const label = ACTION_LABELS[action];
	const parts = [`${label} ${response.applied}`];
	if (response.skipped.length) parts.push(`skipped ${response.skipped.length}`);
	if (response.errors.length) parts.push(`${response.errors.length} failed`);
	const message = parts.join(', ');
	if (response.errors.length > 0) toasts.error(message);
	else toasts.success(message);
}
