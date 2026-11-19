<script lang="ts">
	import { Badge, type BadgeVariant } from '@media-set/core-ui';
	import type { TorrentRowDto } from '$lib/api/generated/TorrentRowDto';
	import { rowKey } from '$lib/stores/torrents.reducer';
	import { percentOf, stateLabel, stateTone, type Column } from './columns';

	interface Props {
		row: TorrentRowDto;
		columns: Column[];
		index: number;
		selected: boolean;
		onSelect: (key: string, event: { shiftKey: boolean; ctrlKey: boolean }) => void;
		onOpen: (row: TorrentRowDto) => void;
	}

	let { row, columns, index, selected, onSelect, onOpen }: Props = $props();

	const key = $derived(rowKey(row));
	const percent = $derived(percentOf(row));

	const TONE_VARIANTS: Record<ReturnType<typeof stateTone>, BadgeVariant> = {
		ok: 'success',
		active: 'primary',
		warn: 'warning',
		danger: 'danger',
		muted: 'grey'
	};

	function onKeydown(e: KeyboardEvent) {
		if (e.key === 'Enter') onOpen(row);
	}
</script>

<div
	class="row"
	class:selected
	role="row"
	aria-rowindex={index}
	aria-selected={selected}
	tabindex="-1"
	onclick={(e) => onSelect(key, { shiftKey: e.shiftKey, ctrlKey: e.ctrlKey || e.metaKey })}
	ondblclick={() => onOpen(row)}
	onkeydown={onKeydown}
>
	<span class="cell select">
		<input
			type="checkbox"
			checked={selected}
			aria-label="Select {row.name}"
			onclick={(e) => e.stopPropagation()}
			onchange={() => onSelect(key, { shiftKey: false, ctrlKey: true })}
		/>
	</span>
	{#each columns as column (column.key)}
		<span class="cell" class:numeric={column.numeric} style="width: {column.width}px">
			{#if column.key === 'state'}
				<Badge variant={TONE_VARIANTS[stateTone(row)]} size="sm">{stateLabel(row.state)}</Badge>
			{:else if column.key === 'progress'}
				<span class="bar" role="progressbar" aria-valuenow={percent} aria-valuemin="0" aria-valuemax="100">
					<span class="bar-fill" class:done={row.progress >= 1} style="width: {percent}%"></span>
					<span class="bar-label">{percent}%</span>
				</span>
			{:else}
				{column.format(row)}
			{/if}
		</span>
	{/each}
</div>

<style>
	.row {
		display: flex;
		align-items: center;
		height: 44px;
		border-bottom: 1px solid var(--cui-glass-border);
		cursor: pointer;
	}

	.row:hover {
		background: var(--cui-surface-hover);
	}

	.row.selected,
	.row.selected:hover {
		background: var(--cui-surface-selected);
	}

	.row:focus-visible {
		outline: 2px solid var(--cui-input-focus);
		outline-offset: -2px;
	}

	.cell {
		padding: 0 0.75rem;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
		color: var(--cui-text-primary);
		font-size: var(--cui-text-sm);
		display: flex;
		align-items: center;
	}

	.cell.numeric {
		justify-content: flex-end;
		font-variant-numeric: tabular-nums;
	}

	.cell.select {
		width: 44px;
		flex: 0 0 44px;
		justify-content: center;
	}

	.bar {
		position: relative;
		width: 100%;
		height: 8px;
		background: var(--cui-surface-2);
		border-radius: 999px;
		overflow: hidden;
	}

	.bar-fill {
		position: absolute;
		top: 0;
		bottom: 0;
		left: 0;
		background: var(--cui-primary);
		transition: width var(--cui-duration-fast, 120ms) var(--cui-ease-standard, ease);
	}

	.bar-fill.done {
		background: var(--cui-success);
	}

	.bar-label {
		position: absolute;
		inset: 0;
		display: flex;
		align-items: center;
		justify-content: center;
		font-size: var(--cui-text-xs);
		color: var(--cui-text-primary);
		mix-blend-mode: difference;
	}
</style>
