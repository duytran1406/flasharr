<script lang="ts">
	import { onMount } from 'svelte';
	import { torrents } from '$lib/stores/torrents.svelte';
	import { rowKey } from '$lib/stores/torrents.reducer';
	import type { TorrentRowDto } from '$lib/api/generated/TorrentRowDto';
	import { visibleColumns, type Column, type ColumnKey } from './columns';
	import { virtualRange } from './virtualRange';
	import TorrentRow from './TorrentRow.svelte';

	interface Props {
		hidden: ReadonlySet<ColumnKey>;
		onSelect: (key: string, event: { shiftKey: boolean; ctrlKey: boolean }) => void;
		onOpen: (row: TorrentRowDto) => void;
	}

	let { hidden, onSelect, onOpen }: Props = $props();

	let scroller = $state<HTMLElement | null>(null);
	let scrollTop = $state(0);
	let viewportHeight = $state(600);
	let lastSelectedKey: string | null = null;
	let resizeObserver: ResizeObserver | null = null;
	let phone = $state(false);

	// Phone (<768px, spec 12.3): only name/state/size/progress remain.
	const columns = $derived.by(() => {
		const cols = visibleColumns(hidden, torrents.multiInstance);
		return phone ? cols.filter((c) => c.mobile) : cols;
	});
	const totalWidth = $derived(columns.reduce((sum, c) => sum + c.width, 0));
	const range = $derived(
		virtualRange({ scrollTop, viewportHeight, totalRows: torrents.rows.length })
	);
	const visibleRows = $derived.by(() => {
		const end = Math.min(range.end, torrents.rows.length);
		return torrents.rows.slice(range.start, end);
	});

	function onScroll(e: Event) {
		const target = e.currentTarget as HTMLElement;
		scrollTop = target.scrollTop;
		viewportHeight = target.clientHeight;
	}

	function measure() {
		if (scroller) viewportHeight = scroller.clientHeight;
	}

	function handleSelect(key: string, event: { shiftKey: boolean; ctrlKey: boolean }) {
		if (event.shiftKey && lastSelectedKey) {
			torrents.range(lastSelectedKey, key);
			return;
		}
		lastSelectedKey = key;
		onSelect(key, event);
	}

	function headClick(column: Column) {
		if (column.sort) torrents.setSort(column.sort);
	}

	function sortIndicator(column: Column): string {
		if (!column.sort || torrents.query.sort !== column.sort) return '';
		return torrents.query.order === 'asc' ? '↑' : '↓';
	}

	function ariaSort(column: Column): 'ascending' | 'descending' | 'none' {
		if (!column.sort || torrents.query.sort !== column.sort) return 'none';
		return torrents.query.order === 'asc' ? 'ascending' : 'descending';
	}

	onMount(() => {
		measure();
		if (scroller && typeof ResizeObserver !== 'undefined') {
			resizeObserver = new ResizeObserver(measure);
			resizeObserver.observe(scroller);
		}
		const mq = window.matchMedia('(max-width: 767px)');
		const onMq = () => (phone = mq.matches);
		onMq();
		mq.addEventListener('change', onMq);
		return () => {
			resizeObserver?.disconnect();
			mq.removeEventListener('change', onMq);
		};
	});
</script>

<div class="torrent-table">
	<div class="header" style="min-width: {totalWidth}px" role="row">
		<span class="cell select" role="columnheader"></span>
		{#each columns as column (column.key)}
			<button
				type="button"
				class="cell head"
				class:numeric={column.numeric}
				style="width: {column.width}px"
				role="columnheader"
				aria-sort={ariaSort(column)}
				onclick={() => headClick(column)}
			>
				<span class="head-label">{column.label}</span>
				<span class="indicator">{sortIndicator(column)}</span>
			</button>
		{/each}
	</div>

	<div class="scroller" bind:this={scroller} onscroll={onScroll} role="grid" aria-rowcount={torrents.total ?? 0}>
		<div class="spacer" style="height: {range.totalHeight}px"></div>
		<div class="slice" style="top: {range.offsetTop}px; min-width: {totalWidth}px">
			{#each visibleRows as row, i (rowKey(row))}
				<TorrentRow
					{row}
					{columns}
					index={range.start + i + 1}
					selected={torrents.selectionOf(rowKey(row))}
					onSelect={handleSelect}
					{onOpen}
				/>
			{/each}
		</div>
		{#if torrents.rows.length === 0 && !torrents.loading}
			<div class="empty-message">No torrents match the current filters.</div>
		{/if}
	</div>
</div>

<style>
	.torrent-table {
		display: flex;
		flex-direction: column;
		min-height: 0;
		flex: 1;
		background: var(--cui-glass);
		border: 1px solid var(--cui-glass-border);
		border-radius: var(--cui-radius-md);
		overflow: hidden;
	}

	.header {
		display: flex;
		align-items: stretch;
		border-bottom: 1px solid var(--cui-glass-border);
		background: var(--cui-surface-1);
		min-height: 40px;
		position: sticky;
		top: 0;
		z-index: 2;
	}

	.head {
		display: flex;
		align-items: center;
		gap: 0.35rem;
		padding: 0 0.75rem;
		background: transparent;
		border: 0;
		color: var(--cui-text-secondary);
		font: inherit;
		font-size: var(--cui-text-xs);
		font-weight: 700;
		letter-spacing: 0.08em;
		text-transform: uppercase;
		text-align: left;
		cursor: pointer;
	}

	.head.numeric {
		justify-content: flex-end;
	}

	.head:hover {
		color: var(--cui-text-primary);
	}

	.head-label {
		flex: 1;
	}

	.indicator {
		color: var(--cui-primary);
		min-width: 1ch;
	}

	.scroller {
		flex: 1;
		overflow: auto;
		position: relative;
		min-height: 0;
	}

	.spacer {
		width: 1px;
		visibility: hidden;
	}

	.slice {
		position: absolute;
		left: 0;
		right: 0;
	}

	.cell {
		padding: 0 0.75rem;
		display: flex;
		align-items: center;
	}

	.cell.select {
		width: 44px;
		flex: 0 0 44px;
	}

	.empty-message {
		padding: 2rem;
		text-align: center;
		color: var(--cui-text-secondary);
	}
</style>
