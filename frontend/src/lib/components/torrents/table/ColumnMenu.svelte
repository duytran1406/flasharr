<script lang="ts">
	import { COLUMNS, type ColumnKey } from './columns';

	interface Props {
		hidden: ReadonlySet<ColumnKey>;
		open: boolean;
		multiInstance: boolean;
		onToggle: (key: ColumnKey) => void;
		onClose: () => void;
	}

	let { hidden, open, multiInstance, onToggle, onClose }: Props = $props();

	const selectable = $derived(
		COLUMNS.filter((column) => column.key !== 'instance_id' || multiInstance)
	);
</script>

{#if open}
	<div class="column-menu" role="group" aria-label="Visible columns">
		{#each selectable as column (column.key)}
			<label class="column-option">
				<input
					type="checkbox"
					checked={!hidden.has(column.key)}
					onchange={() => onToggle(column.key)}
				/>
				{column.label}
			</label>
		{/each}
		<button type="button" class="done" onclick={onClose}>Done</button>
	</div>
{/if}

<style>
	.column-menu {
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(140px, 1fr));
		gap: 0.25rem 1rem;
		padding: 0.75rem 1rem;
		background: var(--cui-surface-1);
		border: 1px solid var(--cui-glass-border);
		border-radius: var(--cui-radius-md);
	}

	.column-option {
		display: flex;
		align-items: center;
		gap: 0.5rem;
		min-height: 44px;
		font-size: var(--cui-text-sm);
		color: var(--cui-text-secondary);
		cursor: pointer;
	}

	.done {
		grid-column: 1 / -1;
		justify-self: end;
		background: transparent;
		border: 1px solid var(--cui-glass-border);
		border-radius: var(--cui-radius-sm);
		color: var(--cui-text-primary);
		cursor: pointer;
		min-height: 44px;
		padding: 0 1rem;
	}
</style>
