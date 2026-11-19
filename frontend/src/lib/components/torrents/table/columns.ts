/**
 * Column configuration for the torrents table (spec section 4).
 *
 * Each column knows its wire key, label, default visibility, pixel width and a
 * formatter. `sort` is the backend sort key (`SortKey::as_str`), or null for
 * columns the server cannot sort (ratio is derived, instance is not a sort key).
 *
 * Formatters take the generated `TorrentRowDto`; columns do not mutate rows.
 */

import type { TorrentRowDto } from '$lib/api/generated/TorrentRowDto';
import { byteStyles, durationStyles, formatBytes, formatDuration, formatSpeed, speedStyles } from '$lib/utils/format';

export type ColumnKey =
	| 'name'
	| 'state'
	| 'size'
	| 'progress'
	| 'dlspeed'
	| 'upspeed'
	| 'eta'
	| 'num_seeds'
	| 'num_leechs'
	| 'ratio'
	| 'added_on'
	| 'completion_on'
	| 'category'
	| 'tags'
	| 'save_path'
	| 'tracker_host'
	| 'instance_id';

export interface Column {
	key: ColumnKey;
	label: string;
	defaultVisible: boolean;
	width: number;
	/** Backend sort key, or null when the server cannot sort this column. */
	sort: string | null;
	/** Numeric columns are right-aligned. */
	numeric?: boolean;
	format: (row: TorrentRowDto) => string;
	/** Width class used on phones (compact columns stay, the rest hide). */
	mobile?: boolean;
}

const bytes = (n: bigint | number) => Number(n);
const speed = (n: bigint) => formatSpeed(Number(n), speedStyles.torrents);
const duration = (n: bigint) => formatDuration(Number(n), durationStyles.torrents);

/** Raw qBittorrent state word → display label (spec section 3.1 table). */
const STATE_LABELS: Record<string, string> = {
	downloading: 'Downloading',
	forcedDL: 'Downloading',
	uploading: 'Seeding',
	forcedUP: 'Seeding',
	stalledDL: 'Waiting for peers',
	stalledUP: 'Seeding stalled',
	pausedDL: 'Paused',
	pausedUP: 'Paused',
	checkingDL: 'Checking',
	checkingUP: 'Checking',
	checkingResumeData: 'Checking',
	queuedDL: 'Queued',
	queuedUP: 'Queued',
	metaDL: 'Waiting for metadata',
	moving: 'Moving',
	missingFiles: 'Missing files',
	error: 'Error'
};

/** Display label for a raw state word; unknown words pass through. */
export function stateLabel(state: string): string {
	return STATE_LABELS[state] ?? state;
}

/** Semantic badge kind for a raw state word (maps to colour tokens). */
export type StateTone = 'ok' | 'active' | 'warn' | 'danger' | 'muted';

export function stateTone(row: TorrentRowDto): StateTone {
	if (row.state === 'error' || row.state === 'missingFiles') return 'danger';
	if (row.state === 'stalledDL' || row.state === 'metaDL') return 'warn';
	if (row.state === 'downloading' || row.state === 'forcedDL') return 'active';
	if (row.state === 'uploading' || row.state === 'forcedUP' || row.progress >= 1) return 'ok';
	if (row.state.startsWith('paused') || row.state.startsWith('queued') || row.state === 'moving') {
		return 'muted';
	}
	return 'active';
}

/** Ratio as `x.xx`; NaN sorts as "—". Derived `downloaded / size` (spec §4). */
export function ratioOf(row: TorrentRowDto): number {
	const size = bytes(row.size);
	return size > 0 ? bytes(row.downloaded) / size : Number.NaN;
}

/** Percent 0–100 for progress bars and `aria-valuenow`. */
export function percentOf(row: TorrentRowDto): number {
	return Math.round(Math.max(0, Math.min(1, row.progress)) * 100);
}

export const COLUMNS: Column[] = [
	{
		key: 'name',
		label: 'Name',
		defaultVisible: true,
		width: 320,
		sort: 'name',
		mobile: true,
		format: (row) => row.name
	},
	{
		key: 'state',
		label: 'State',
		defaultVisible: true,
		width: 150,
		sort: 'state',
		mobile: true,
		format: (row) => stateLabel(row.state)
	},
	{
		key: 'size',
		label: 'Size',
		defaultVisible: true,
		width: 90,
		sort: 'size',
		numeric: true,
		mobile: true,
		format: (row) => formatBytes(bytes(row.size), byteStyles.torrents)
	},
	{
		key: 'progress',
		label: 'Progress',
		defaultVisible: true,
		width: 120,
		sort: 'progress',
		mobile: true,
		format: (row) => `${percentOf(row)}%`
	},
	{
		key: 'dlspeed',
		label: 'DL',
		defaultVisible: true,
		width: 100,
		sort: 'dlspeed',
		numeric: true,
		/* Hidden when idle and not downloading (spec §4). */
		format: (row) => (Number(row.dlspeed) === 0 ? '' : speed(row.dlspeed))
	},
	{
		key: 'upspeed',
		label: 'UL',
		defaultVisible: true,
		width: 100,
		sort: 'upspeed',
		numeric: true,
		format: (row) => (Number(row.upspeed) === 0 ? '' : speed(row.upspeed))
	},
	{
		key: 'eta',
		label: 'ETA',
		defaultVisible: true,
		width: 80,
		sort: 'eta',
		numeric: true,
		format: (row) => duration(row.eta)
	},
	{
		key: 'num_seeds',
		label: 'Seeds',
		defaultVisible: false,
		width: 70,
		sort: 'seeds',
		numeric: true,
		format: (row) => String(row.num_seeds)
	},
	{
		key: 'num_leechs',
		label: 'Leeches',
		defaultVisible: false,
		width: 70,
		sort: 'leeches',
		numeric: true,
		format: (row) => String(row.num_leechs)
	},
	{
		key: 'ratio',
		label: 'Ratio',
		defaultVisible: false,
		width: 70,
		sort: null,
		numeric: true,
		format: (row) => {
			const ratio = ratioOf(row);
			return Number.isNaN(ratio) ? '—' : ratio.toFixed(2);
		}
	},
	{
		key: 'added_on',
		label: 'Added',
		defaultVisible: false,
		width: 120,
		sort: 'added_on',
		format: (row) => (row.added_on > 0 ? new Date(row.added_on * 1000).toLocaleDateString() : '—')
	},
	{
		key: 'completion_on',
		label: 'Completed',
		defaultVisible: false,
		width: 120,
		sort: 'completed_on',
		format: (row) =>
			row.completion_on > 0 ? new Date(row.completion_on * 1000).toLocaleDateString() : '—'
	},
	{
		key: 'category',
		label: 'Category',
		defaultVisible: false,
		width: 110,
		sort: 'category',
		format: (row) => row.category || '—'
	},
	{
		key: 'tags',
		label: 'Tags',
		defaultVisible: false,
		width: 120,
		sort: 'tag',
		format: (row) => (row.tags.length ? row.tags.join(', ') : '—')
	},
	{
		key: 'save_path',
		label: 'Save path',
		defaultVisible: false,
		width: 180,
		sort: 'save_path',
		format: (row) => row.save_path || '—'
	},
	{
		key: 'tracker_host',
		label: 'Tracker',
		defaultVisible: false,
		width: 120,
		sort: 'tracker',
		format: (row) => row.tracker_host ?? 'unknown'
	},
	{
		key: 'instance_id',
		label: 'Instance',
		defaultVisible: true,
		width: 110,
		sort: null,
		format: (row) => row.instance_id
	}
];

/** The columns to render given the user's visibility set and instance count. */
export function visibleColumns(hidden: ReadonlySet<ColumnKey>, multiInstance: boolean): Column[] {
	return COLUMNS.filter((column) => {
		if (column.key === 'instance_id' && !multiInstance) return false;
		return !hidden.has(column.key);
	});
}
