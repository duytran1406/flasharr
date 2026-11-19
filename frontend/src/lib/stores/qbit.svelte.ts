/**
 * qBittorrent instances + torrents store (Svelte 5 runes) for the /torrents page.
 *
 * REST: /api/plugin-instances (plugin='qbittorrent'), /api/torrents, /api/torrents/actions
 * Live: torrent:<instance> websocket topic via realtime() (spec §16).
 *
 * Instance ids are plugin-qualified (`qbittorrent:<bare>`) to match the torrent
 * API's `instance_id` and the websocket topic. The plugin-instances CRUD API
 * uses bare ids, so save/delete/test strip the prefix internally.
 *
 * Torrent rows and selection entries are keyed `"<instance_id>:<hash>"`.
 * Mutating actions toast their result (success → toasts.success, else error).
 */
import {
	actionTorrents,
	addTorrentMagnet,
	del,
	get,
	listTorrentInstances,
	listTorrents,
	post,
	put,
	torrentCategories,
	torrentFiles,
	torrentPeers,
	torrentTags,
	torrentTrackers,
	uploadTorrentFile
} from '$lib/api/client';
import { realtime, type ViewHandlers } from '$lib/api/socket';
import type { ActionRequest } from '$lib/api/generated/ActionRequest';
import type { ActionResponse } from '$lib/api/generated/ActionResponse';
import type { AddRequest } from '$lib/api/generated/AddRequest';
import type { HealthCheckDto } from '$lib/api/generated/HealthCheckDto';
import type { PluginInstanceDto } from '$lib/api/generated/PluginInstanceDto';
import type { TorrentListQuery } from '$lib/api/generated/TorrentListQuery';
import type { TorrentRowDto } from '$lib/api/generated/TorrentRowDto';
import type { ViewFrameDto } from '$lib/api/generated/ViewFrameDto';
import { SvelteMap, SvelteSet } from 'svelte/reactivity';
import { toasts } from './toasts';
import { pruneTorrentSelection, type UnifiedTorrentRow } from './qbitReducer';

// ============================================================================
// Types
// ============================================================================

const PLUGIN = 'qbittorrent';

/**
 * Instance as seen by the UI. `id` is plugin-qualified (`qbittorrent:<bare>`)
 * so it matches `TorrentRowDto.instance_id` and the websocket topic.
 */
export interface QbitInstance {
	id: string;
	name: string;
	url: string;
	username: string;
	enabled: boolean;
	default_category: string | null;
	save_path: string | null;
	poll_interval_secs: number;
	sync_health: string;
	last_sync_at: string | null;
	app_version: string | null;
	webapi_version: string | null;
	last_seen_at: string | null;
	last_error: string | null;
	created_at: string;
	updated_at: string;
	has_password: boolean;
}

/**
 * Create (no id) or update (id) an instance. `id` may be qualified or bare;
 * the store strips the prefix before calling the plugin-instances API.
 */
export interface QbitInstanceInput {
	id?: string;
	has_password?: boolean;
	name: string;
	url: string;
	username?: string | null;
	password?: string | null;
	enabled?: boolean;
	default_category?: string | null;
	save_path?: string | null;
	poll_interval_secs?: number;
}

/** qBittorrent /transfer/info (extra keys passed through). */
export interface QbitTransferInfo {
	dl_info_speed?: number;
	up_info_speed?: number;
	dl_info_data?: number;
	up_info_data?: number;
	connection_status?: string;
	free_space_on_disk?: number;
	[key: string]: unknown;
}

export interface QbitTransferHealth {
	sync_health: string;
	last_sync_at?: string | null;
}

/** Generic action response (`results` only on bulk hash actions). */
export interface QbitActionResult {
	success: boolean;
	message?: string;
	error?: string;
	results?: Array<{ hash: string; success: boolean; message?: string }>;
}

export interface QbitTorrentFilters {
	status: string;
	category: string;
	tag: string;
	tracker: string;
}

export interface QbitFilterOptions {
	status: string[];
	category: string[];
	tag: string[];
	tracker: string[];
}

export type QbitTorrentAction =
	| 'pause'
	| 'resume'
	| 'delete'
	| 'recheck'
	| 'reannounce'
	| 'set-category'
	| 'set-tags'
	| 'queue/top'
	| 'queue/up'
	| 'queue/down'
	| 'queue/bottom'
	| (string & {});

export type QbitDetailKind = 'properties' | 'files' | 'trackers' | 'peers' | 'piece-states' | (string & {});

export interface QbitAddTorrentOptions {
	category?: string;
	savepath?: string;
	tags?: string;
	paused?: boolean;
	stopped?: boolean;
	skip_checking?: boolean;
	sequential_download?: boolean;
	first_last_piece_prio?: boolean;
}

export interface QbitCreateTorrentPayload {
	source_path: string;
	save_path?: string;
	torrent_name?: string;
	trackers?: string;
	source?: string;
	private?: boolean;
	start_seeding?: boolean;
}

export interface QbitPreferences {
	dl_limit?: number;
	up_limit?: number;
	alt_dl_limit?: number;
	alt_up_limit?: number;
	max_ratio_enabled?: boolean;
	max_ratio?: number;
	max_seeding_time_enabled?: boolean;
	max_seeding_time?: number;
	queueing_enabled?: boolean;
	max_active_downloads?: number;
	max_active_uploads?: number;
	[key: string]: unknown;
}

// ============================================================================
// Helpers
// ============================================================================

const NO_INSTANCE = 'No qBittorrent instance selected';
const NOT_AVAILABLE = 'Not available in this build';

function toastResult(result: QbitActionResult, success: string, failure: string) {
	if (result.success) toasts.success(result.message || success);
	else toasts.error(result.message || failure);
}

/** Strip the `qbittorrent:` prefix; bare ids pass through unchanged. */
function bareId(qualified: string): string {
	const prefix = `${PLUGIN}:`;
	return qualified.startsWith(prefix) ? qualified.slice(prefix.length) : qualified;
}

/** Map qBittorrent state word to Flasharr state. */
function mapFlasharrState(state: string, progress: number): string {
	const s = (state ?? '').toLowerCase();
	if (progress >= 1 && (s.includes('up') || s.includes('paused'))) return 'COMPLETED';
	if (s.includes('pause')) return 'PAUSED';
	if (s.includes('error') || s.includes('missing')) return 'FAILED';
	if (s.includes('check') || s.includes('meta')) return 'STARTING';
	if (s.includes('queue')) return 'QUEUED';
	return 'DOWNLOADING';
}

/** Adapt TorrentRowDto → UnifiedTorrentRow. */
function rowFromDto(dto: TorrentRowDto): UnifiedTorrentRow {
	const tags = Array.isArray(dto.tags) ? dto.tags.join(',') : '';
	const downloaded = Number(dto.downloaded ?? 0);
	const size = Number(dto.size ?? 0);
	const ratio = size > 0 ? downloaded / size : 0;
	return {
		instance_id: dto.instance_id,
		hash: dto.hash,
		name: dto.name,
		state: dto.state,
		flasharr_state: mapFlasharrState(dto.state, dto.progress),
		progress: dto.progress ?? 0,
		size,
		downloaded,
		uploaded: 0,
		dlspeed: Number(dto.dlspeed ?? 0),
		upspeed: Number(dto.upspeed ?? 0),
		eta: Number(dto.eta ?? 0),
		ratio,
		category: dto.category ?? '',
		tags,
		tracker: dto.tracker_host ?? '',
		added_on: Number(dto.added_on ?? 0),
		completion_on: Number(dto.completion_on ?? 0),
		amount_left: Number(dto.amount_left ?? 0),
		num_seeds: Number(dto.num_seeds ?? 0),
		num_leechs: Number(dto.num_leechs ?? 0),
		updated_at: new Date().toISOString(),
		save_path: dto.save_path,
		content_path: dto.content_path
	};
}

/** Map PluginInstanceDto → QbitInstance (qualified id). */
function instanceFromPlugin(dto: PluginInstanceDto): QbitInstance {
	const settings = dto.settings || {};
	const url = typeof settings.url === 'string' ? settings.url : '';
	const username = typeof settings.username === 'string' ? settings.username : 'admin';
	const category = typeof settings.category === 'string' ? settings.category : null;
	const savePath = typeof settings.save_path === 'string' ? settings.save_path : null;
	const pollInterval = typeof settings.poll_interval_secs === 'number' ? settings.poll_interval_secs : 10;
	const hasPassword = dto.secrets.some((s) => s.name === 'password' && s.set);
	return {
		id: `${PLUGIN}:${dto.id}`,
		name: dto.name,
		url,
		username,
		enabled: dto.enabled,
		default_category: category,
		save_path: savePath,
		poll_interval_secs: pollInterval,
		sync_health: 'unknown',
		last_sync_at: null,
		app_version: null,
		webapi_version: null,
		last_seen_at: null,
		last_error: null,
		created_at: new Date(dto.created_at).toISOString(),
		updated_at: new Date(dto.updated_at).toISOString(),
		has_password: hasPassword
	};
}

/** Map action name from UI to backend. */
function mapActionName(action: string): string {
	if (action === 'set-category') return 'set_category';
	if (action === 'set-tags') return 'set_tags';
	return action;
}

function stub(message: string = NOT_AVAILABLE): QbitActionResult {
	return { success: false, message };
}

// ============================================================================
// Store
// ============================================================================

class QbitStore {
	instances = $state<QbitInstance[]>([]);
	selectedInstanceId = $state('');
	torrents = new SvelteMap<string, UnifiedTorrentRow>();
	transferInfo = new SvelteMap<string, QbitTransferInfo>();
	transferHealth = new SvelteMap<string, QbitTransferHealth>();
	selectedHashes = new SvelteSet<string>();
	categoryNames = $state<string[]>([]);
	tagNames = $state<string[]>([]);
	filterOptions = $state<QbitFilterOptions>({ status: [], category: [], tag: [], tracker: [] });
	detailCache = new SvelteMap<string, unknown>();
	loading = $state(false);
	error = $state<string | null>(null);
	search = $state('');
	filters = $state<QbitTorrentFilters>({ status: '', category: '', tag: '', tracker: '' });
	liveTopic = $state<string | null>(null);

	torrentList: UnifiedTorrentRow[] = $derived.by(() =>
		Array.from(this.torrents.values())
			.filter((t) => !this.selectedInstanceId || t.instance_id === this.selectedInstanceId)
			.filter(
				(t) =>
					!this.search ||
					`${t.name} ${t.hash} ${t.tracker}`.toLowerCase().includes(this.search.toLowerCase())
			)
			.filter((t) => !this.filters.status || t.state.toLowerCase().includes(this.filters.status.toLowerCase()))
			.filter((t) => !this.filters.category || t.category === this.filters.category)
			.filter(
				(t) =>
					!this.filters.tag ||
					t.tags
						.split(',')
						.map((tag) => tag.trim())
						.includes(this.filters.tag)
			)
			.filter(
				(t) => !this.filters.tracker || t.tracker.toLowerCase().includes(this.filters.tracker.toLowerCase())
			)
			.sort((a, b) => b.added_on - a.added_on)
	);

	selectedInstance: QbitInstance | undefined = $derived.by(() =>
		this.instances.find((i) => i.id === this.selectedInstanceId)
	);

	// --------------------------------------------------------------------------
	// Instances
	// --------------------------------------------------------------------------

	async fetchInstances(): Promise<void> {
		this.loading = true;
		try {
			const all = await get<PluginInstanceDto[]>('/api/plugin-instances');
			this.instances = all.filter((i) => i.plugin === PLUGIN).map(instanceFromPlugin);
			const current = this.instances.find((i) => i.id === this.selectedInstanceId && i.enabled);
			this.selectedInstanceId = current?.id || this.instances.find((i) => i.enabled)?.id || '';
			await Promise.all([this.fetchTorrents(), this.fetchTransferInfo()]);
			// Re-register the live view when the selected instance changes.
			if (this.selectedInstanceId) this.connectLive(this.selectedInstanceId);
			else this.stopLive();
		} catch (err) {
			this.error = err instanceof Error ? err.message : 'Failed to load qBittorrent instances';
		} finally {
			this.loading = false;
		}
	}

	async saveInstance(input: QbitInstanceInput): Promise<QbitInstance> {
		const bare = input.id ? bareId(input.id) : undefined;
		const settings: Record<string, unknown> = {
			url: input.url,
			username: input.username ?? 'admin',
			category: input.default_category ?? null,
			save_path: input.save_path ?? null,
			poll_interval_secs: input.poll_interval_secs ?? 10
		};
		const secrets: Record<string, string | null> = {};
		// Only send password when non-empty; omitted secrets keep their stored value.
		if (input.password) {
			secrets.password = input.password;
		}
		let saved: PluginInstanceDto;
		if (bare) {
			saved = await put<PluginInstanceDto>(`/api/plugin-instances/${bare}`, {
				name: input.name,
				enabled: input.enabled ?? true,
				settings,
				secrets
			});
		} else {
			saved = await post<PluginInstanceDto>('/api/plugin-instances', {
				plugin: PLUGIN,
				name: input.name,
				enabled: input.enabled ?? true,
				settings,
				secrets
			});
		}
		await this.fetchInstances();
		const qualified = `${PLUGIN}:${saved.id}`;
		if (saved.enabled) this.selectedInstanceId = qualified;
		return instanceFromPlugin(saved);
	}

	async deleteInstance(id: string): Promise<void> {
		await del(`/api/plugin-instances/${bareId(id)}`);
		await this.fetchInstances();
	}

	async testInstance(id: string): Promise<QbitActionResult> {
		try {
			const result = await post<HealthCheckDto>(`/api/plugin-instances/${bareId(id)}/test`);
			return {
				success: result.healthy,
				message: result.message || (result.healthy ? 'Connection successful' : 'Connection failed')
			};
		} catch (err) {
			return {
				success: false,
				message: err instanceof Error ? err.message : 'Connection test failed'
			};
		}
	}

	// --------------------------------------------------------------------------
	// Torrents
	// --------------------------------------------------------------------------

	async fetchTorrents(): Promise<void> {
		if (!this.selectedInstanceId) {
			this.torrents.clear();
			return;
		}
		this.loading = true;
		this.error = null;
		try {
			const query = this.buildQuery(200);
			const response = await listTorrents(query);
			const rows = response.items.map(rowFromDto);

			const prefix = `${this.selectedInstanceId}:`;
			for (const key of [...this.torrents.keys()]) {
				if (key.startsWith(prefix)) this.torrents.delete(key);
			}
			for (const row of rows) this.torrents.set(`${row.instance_id}:${row.hash}`, row);
			this.pruneSelection();

			if (response.facets) {
				this.filterOptions = {
					status: response.facets.states.map((f) => f.value).sort(),
					category: response.facets.categories.map((f) => f.value).sort(),
					tag: response.facets.tags.map((f) => f.value).sort(),
					tracker: response.facets.trackers.map((f) => f.value).sort()
				};
			}
		} catch (err) {
			this.error = err instanceof Error ? err.message : 'Failed to load torrents';
			throw err;
		} finally {
			this.loading = false;
		}
	}

	private buildQuery(limit: number): Partial<TorrentListQuery> {
		const query: Partial<TorrentListQuery> = {
			sort: 'added_on',
			order: 'desc',
			limit,
			offset: 0,
			state: [],
			category: [],
			tag: [],
			tracker: [],
			instance: this.selectedInstanceId ? [this.selectedInstanceId] : [],
			text: this.search || null,
			text_field: null
		};
		if (this.filters.status) query.state = [this.filters.status];
		if (this.filters.category) query.category = [this.filters.category];
		if (this.filters.tag) query.tag = [this.filters.tag];
		if (this.filters.tracker) query.tracker = [this.filters.tracker];
		return query;
	}

	async fetchFilterOptionRows(): Promise<UnifiedTorrentRow[]> {
		if (!this.selectedInstanceId) return [];
		try {
			const response = await listTorrents({
				sort: 'added_on',
				order: 'desc',
				limit: 200,
				offset: 0,
				state: [],
				category: [],
				tag: [],
				tracker: [],
				instance: [this.selectedInstanceId],
				text: null,
				text_field: null
			});
			return response.items.map(rowFromDto);
		} catch {
			return [];
		}
	}

	async fetchTransferInfo(): Promise<void> {
		if (!this.selectedInstanceId) return;
		try {
			const instances = await listTorrentInstances();
			const found = instances.find((i) => i.id === this.selectedInstanceId);
			if (!found) return;
			this.transferInfo.set(this.selectedInstanceId, {
				dl_info_speed: Number(found.dl_speed ?? 0),
				up_info_speed: Number(found.ul_speed ?? 0),
				connection_status: found.connection_status || 'unknown'
			});
			this.transferHealth.set(this.selectedInstanceId, {
				sync_health: found.healthy ? 'ok' : 'error',
				last_sync_at: null
			});
		} catch {
			// Not fatal: transfer info is optional UI sugar.
		}
	}

	// --------------------------------------------------------------------------
	// Mutations (selected instance)
	// --------------------------------------------------------------------------

	private requireInstance(): string {
		if (!this.selectedInstanceId) throw new Error(NO_INSTANCE);
		return this.selectedInstanceId;
	}

	async createTorrent(payload: QbitCreateTorrentPayload): Promise<QbitActionResult> {
		void payload;
		this.requireInstance();
		return stub();
	}

	async addTorrent(url: string, options: QbitAddTorrentOptions = {}): Promise<QbitActionResult> {
		const instanceId = this.requireInstance();
		try {
			const body: AddRequest = {
				magnet: url,
				instance: instanceId,
				category: options.category ?? null,
				tags: options.tags ?? null,
				save_path: options.savepath ?? null
			};
			await addTorrentMagnet(body);
			toasts.success('Torrent added');
			return { success: true, message: 'Torrent added' };
		} catch (err) {
			const message = err instanceof Error ? err.message : 'Failed to add torrent';
			toasts.error(message);
			return { success: false, message };
		}
	}

	async addTorrentFile(file: File | Blob, options: QbitAddTorrentOptions = {}): Promise<QbitActionResult> {
		const instanceId = this.requireInstance();
		try {
			const fields: { instance?: string; category?: string; tags?: string; save_path?: string } = {
				instance: instanceId
			};
			if (options.category) fields.category = options.category;
			if (options.tags) fields.tags = options.tags;
			if (options.savepath) fields.save_path = options.savepath;
			await uploadTorrentFile(file as File, fields);
			toasts.success('Torrent file added');
			return { success: true, message: 'Torrent file added' };
		} catch (err) {
			const message = err instanceof Error ? err.message : 'Failed to add torrent file';
			toasts.error(message);
			return { success: false, message };
		}
	}

	async action(
		action: QbitTorrentAction,
		hashes: string[] = this.selectedForCurrentInstance(),
		extra: Record<string, unknown> = {}
	): Promise<QbitActionResult | undefined> {
		if (!this.selectedInstanceId || hashes.length === 0) return;

		const unsupported: string[] = [
			'reannounce',
			'queue/top',
			'queue/up',
			'queue/down',
			'queue/bottom'
		];
		if (unsupported.includes(action)) {
			const result = stub();
			toastResult(result, 'qBittorrent action sent', 'qBittorrent action failed');
			return result;
		}

		const qualifiedHashes = hashes.map((h) =>
			h.includes(':') ? h : `${this.selectedInstanceId}:${h}`
		);
		const body: ActionRequest = {
			action: mapActionName(action),
			hashes: qualifiedHashes,
			filter: null,
			delete_files: (extra.delete_files as boolean | null | undefined) ?? null,
			category: (extra.category as string | null | undefined) ?? null,
			tags: extra.tags != null
				? String(extra.tags)
					.split(',')
					.map((t) => t.trim())
					.filter(Boolean)
				: null
		};

		try {
			const response = await actionTorrents(body);
			const result = this.responseToResult(response);
			toastResult(result, 'qBittorrent action sent', 'qBittorrent action failed');
			return result;
		} catch (err) {
			const message = err instanceof Error ? err.message : 'qBittorrent action failed';
			toasts.error(message);
			return { success: false, message };
		}
	}

	private responseToResult(response: ActionResponse): QbitActionResult {
		const hasErrors = response.errors.length > 0;
		const parts = [`Applied ${response.applied}`];
		if (response.skipped.length) parts.push(`skipped ${response.skipped.length}`);
		if (hasErrors) parts.push(`${response.errors.length} failed`);
		return {
			success: !hasErrors,
			message: parts.join(', '),
			results: response.errors.map((e) => ({ hash: e.hash, success: false, message: e.message }))
		};
	}

	async fetchLabels(): Promise<void> {
		if (!this.selectedInstanceId) return;
		try {
			const [categories, tags] = await Promise.all([
				torrentCategories(this.selectedInstanceId),
				torrentTags(this.selectedInstanceId)
			]);
			this.categoryNames = categories.items.map((c) => c.name);
			this.tagNames = tags.items;
		} catch {
			// Not fatal: labels are optional UI.
		}
	}

	async detail<T = unknown>(hash: string, kind: QbitDetailKind): Promise<T | null> {
		if (!this.selectedInstanceId) return null;
		const cacheKey = `${this.selectedInstanceId}:${hash}:${kind}`;
		if (this.detailCache.has(cacheKey)) return this.detailCache.get(cacheKey) as T;

		let data: unknown = null;
		if (kind === 'files') data = await torrentFiles(this.selectedInstanceId, hash);
		else if (kind === 'trackers') data = await torrentTrackers(this.selectedInstanceId, hash);
		else if (kind === 'peers') data = await torrentPeers(this.selectedInstanceId, hash);
		else return null;

		this.detailCache.set(cacheKey, data);
		return data as T;
	}

	async setFilePriority(hash: string, fileId: number, priority: number): Promise<QbitActionResult> {
		void hash; void fileId; void priority;
		this.requireInstance();
		return stub();
	}

	async preferences(): Promise<QbitPreferences> {
		this.requireInstance();
		throw new Error(NOT_AVAILABLE);
	}

	async savePreferences(preferences: QbitPreferences): Promise<QbitActionResult> {
		void preferences;
		this.requireInstance();
		return stub();
	}

	async setSpeedLimits(
		hashes: string[],
		downloadLimit: number | null | undefined,
		uploadLimit: number | null | undefined
	): Promise<QbitActionResult> {
		void hashes; void downloadLimit; void uploadLimit;
		this.requireInstance();
		return stub();
	}

	async setShareLimits(
		hashes: string[],
		ratioLimit: number | null | undefined,
		seedingTimeLimit: number | null | undefined
	): Promise<QbitActionResult> {
		void hashes; void ratioLimit; void seedingTimeLimit;
		this.requireInstance();
		return stub();
	}

	async postTorrentBody(action: string, body: Record<string, unknown>): Promise<QbitActionResult> {
		this.requireInstance();
		const hashes = (body.hashes as string[] | undefined) || [];
		const result = await this.action(action, hashes, body);
		return result || stub('No hashes provided');
	}

	async renameTorrent(hash: string, name: string): Promise<QbitActionResult> {
		void hash; void name;
		this.requireInstance();
		return stub();
	}

	async renameFile(hash: string, oldPath: string, newName: string): Promise<QbitActionResult> {
		void hash; void oldPath; void newName;
		this.requireInstance();
		return stub();
	}

	async renameFolder(hash: string, oldPath: string, newName: string): Promise<QbitActionResult> {
		void hash; void oldPath; void newName;
		this.requireInstance();
		return stub();
	}

	async setLocation(hashes: string[], location: string): Promise<QbitActionResult> {
		void hashes; void location;
		this.requireInstance();
		return stub();
	}

	async addPeers(hash: string, peers: string): Promise<QbitActionResult> {
		void hash; void peers;
		this.requireInstance();
		return stub();
	}

	async banPeers(peers: string): Promise<QbitActionResult> {
		void peers;
		this.requireInstance();
		return stub();
	}

	async crossSeed(hash: string, targetInstanceId: string, savePath?: string): Promise<QbitActionResult> {
		void hash; void targetInstanceId; void savePath;
		this.requireInstance();
		return stub();
	}

	// --------------------------------------------------------------------------
	// Local state
	// --------------------------------------------------------------------------

	clearFilters() {
		this.search = '';
		this.filters = { status: '', category: '', tag: '', tracker: '' };
	}

	invalidateDetail(hash: string, kind?: QbitDetailKind) {
		if (!this.selectedInstanceId) return;
		const prefix = `${this.selectedInstanceId}:${hash}:`;
		const exact = kind ? `${prefix}${kind}` : '';
		for (const key of [...this.detailCache.keys()]) {
			if (kind ? key === exact : key.startsWith(prefix)) this.detailCache.delete(key);
		}
	}

	pruneSelection() {
		const pruned = pruneTorrentSelection(
			new Set(this.selectedHashes),
			new Map(this.torrents),
			this.selectedInstanceId
		);
		if (pruned.size !== this.selectedHashes.size) {
			this.selectedHashes.clear();
			for (const key of pruned) this.selectedHashes.add(key);
		}
	}

	connectLive(instanceId: string): void {
		if (!instanceId) return;
		const topic = `torrent:${instanceId}`;
		if (this.liveTopic === topic) return;
		this.stopLive();
		this.liveTopic = topic;
		const handlers: ViewHandlers = {
			onFrame: (frame: ViewFrameDto) => this.applyFrame(frame),
			onResync: () => void this.fetchTorrents()
		};
		const query = this.buildQuery(200) as TorrentListQuery;
		realtime().openView(topic, query, handlers);
	}

	stopLive(): void {
		if (!this.liveTopic) return;
		realtime().closeView(this.liveTopic);
		this.liveTopic = null;
	}

	applyFrame(frame: ViewFrameDto): void {
		if (frame.reset) {
			const prefix = this.selectedInstanceId ? `${this.selectedInstanceId}:` : '';
			for (const key of [...this.torrents.keys()]) {
				if (!prefix || key.startsWith(prefix)) this.torrents.delete(key);
			}
		}
		for (const dto of frame.changed) {
			const row = rowFromDto(dto);
			this.torrents.set(`${row.instance_id}:${row.hash}`, row);
		}
		for (const key of frame.removed) {
			this.torrents.delete(key);
		}
		this.pruneSelection();
	}

	/**
	 * Wire live view for the currently selected instance. Called once from the
	 * root layout; subsequent instance changes are picked up by fetchInstances().
	 */
	initWebSocket() {
		if (this.selectedInstanceId) this.connectLive(this.selectedInstanceId);
	}

	toggle(hash: string) {
		if (!this.selectedInstanceId) return;
		const key = `${this.selectedInstanceId}:${hash}`;
		if (this.selectedHashes.has(key)) this.selectedHashes.delete(key);
		else this.selectedHashes.add(key);
	}

	selectOnly(hashes: string[]) {
		const prefix = this.selectedInstanceId ? `${this.selectedInstanceId}:` : '';
		this.selectedHashes.clear();
		for (const hash of hashes) this.selectedHashes.add(`${prefix}${hash}`);
	}

	selectedForCurrentInstance(): string[] {
		const prefix = `${this.selectedInstanceId}:`;
		return Array.from(this.selectedHashes)
			.filter((key) => key.startsWith(prefix))
			.map((key) => key.slice(prefix.length));
	}

	clearSelection() {
		this.selectedHashes.clear();
	}
}

export const qbitStore = new QbitStore();
