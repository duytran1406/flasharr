<script lang="ts">
	import { Button } from '@media-set/core-ui';
	import { libraryWrite } from '$lib/stores/library-write.svelte';
	import type { LibraryKindDto } from '$lib/api/generated/LibraryKindDto';
	import type { BulkEditRequest } from '$lib/api/generated/BulkEditRequest';
	import type { BulkDeleteRequest } from '$lib/api/generated/BulkDeleteRequest';

	/**
	 * Props for BulkActionBar component.
	 * @property kind - Library kind: 'series' or 'movies'
	 * @property selectedIds - Array of selected library IDs
	 * @property onClear - Callback to clear selection
	 * @property onRefresh - Callback to refresh data after changes
	 */
	interface Props {
		kind: LibraryKindDto;
		selectedIds: Array<number | bigint>;
		onClear: () => void;
		onRefresh?: () => void;
	}

	let { kind, selectedIds, onClear, onRefresh }: Props = $props();

	let showEditDialog = $state(false);
	let showDeleteDialog = $state(false);

	const count = $derived(selectedIds.length);
	const isVisible = $derived(count > 0);

	let editMonitored = $state<boolean | null>(null);
	let editTags = $state<string[]>([]);
	let deleteFiles = $state(false);
	let addExclusion = $state(false);

	function openEdit() {
		editMonitored = null;
		editTags = [];
		showEditDialog = true;
	}

	function openDelete() {
		deleteFiles = false;
		addExclusion = false;
		showDeleteDialog = true;
	}

	async function handleBulkEdit() {
		const body: BulkEditRequest = {
			ids: selectedIds.map((id) => BigInt(id)),
			monitored: editMonitored,
			quality_profile_id: null,
			root_folder_id: null,
			tags: editTags.length > 0 ? editTags : null,
			move_files: null
		};

		const result = await libraryWrite.bulkEdit(kind, body);
		if (result) {
			showEditDialog = false;
			onClear();
			if (onRefresh) onRefresh();
		}
	}

	async function handleBulkDelete() {
		const body: BulkDeleteRequest = {
			ids: selectedIds.map((id) => BigInt(id)),
			delete_files: deleteFiles,
			add_import_list_exclusion: addExclusion
		};

		const result = await libraryWrite.bulkDelete(kind, body);
		if (result) {
			showDeleteDialog = false;
			onClear();
			if (onRefresh) onRefresh();
		}
	}
</script>

{#if isVisible}
	<div class="bulk-action-bar">
		<div class="selection-info">
			<span class="material-icons">check_circle</span>
			<span class="count">{count} selected</span>
		</div>

		<div class="actions">
			<Button variant="ghost" onclick={openEdit} disabled={libraryWrite.busy}>
				<span class="material-icons">edit</span>
				Edit
			</Button>
			<Button variant="danger" onclick={openDelete} disabled={libraryWrite.busy}>
				<span class="material-icons">delete</span>
				Delete
			</Button>
			<Button variant="ghost" onclick={onClear}>
				<span class="material-icons">close</span>
				Clear
			</Button>
		</div>
	</div>
{/if}

{#if showEditDialog}
	<div class="dialog-overlay" onclick={() => (showEditDialog = false)} role="presentation">
		<div class="dialog" onclick={(e) => e.stopPropagation()} role="dialog" aria-label="Bulk edit">
			<h3>Bulk Edit {count} Title{count === 1 ? '' : 's'}</h3>

			<div class="form-section">
				<span class="label">Monitoring</span>
				<div class="radio-group">
					<label>
						<input type="radio" bind:group={editMonitored} value={true} />
						Monitored
					</label>
					<label>
						<input type="radio" bind:group={editMonitored} value={false} />
						Unmonitored
					</label>
					<label>
						<input type="radio" bind:group={editMonitored} value={null} />
						No change
					</label>
				</div>
			</div>

			<div class="dialog-actions">
				<Button variant="ghost" onclick={() => (showEditDialog = false)} disabled={libraryWrite.busy}>
					Cancel
				</Button>
				<Button variant="primary" onclick={handleBulkEdit} disabled={libraryWrite.busy} loading={libraryWrite.busy}>
					Apply Changes
				</Button>
			</div>
		</div>
	</div>
{/if}

{#if showDeleteDialog}
	<div class="dialog-overlay" onclick={() => (showDeleteDialog = false)} role="presentation">
		<div class="dialog" onclick={(e) => e.stopPropagation()} role="dialog" aria-label="Bulk delete">
			<h3>Delete {count} Title{count === 1 ? '' : 's'}?</h3>

			<p class="warning">This will remove the titles from your library.</p>

			<label class="check-row danger">
				<input type="checkbox" bind:checked={deleteFiles} />
				Also permanently delete files
			</label>

			{#if deleteFiles}
				<p class="danger-text" role="alert">Files will be permanently deleted.</p>
			{/if}

			<label class="check-row">
				<input type="checkbox" bind:checked={addExclusion} />
				Add to import list exclusion
			</label>

			<div class="dialog-actions">
				<Button variant="ghost" onclick={() => (showDeleteDialog = false)} disabled={libraryWrite.busy}>
					Cancel
				</Button>
				<Button variant="danger" onclick={handleBulkDelete} disabled={libraryWrite.busy} loading={libraryWrite.busy}>
					{deleteFiles ? 'Delete Files' : 'Remove from Library'}
				</Button>
			</div>
		</div>
	</div>
{/if}

<style>
	.bulk-action-bar {
		display: flex;
		justify-content: space-between;
		align-items: center;
		background: var(--cui-surface-elevated, rgba(255, 255, 255, 0.05));
		border: 1px solid var(--cui-border-subtle, rgba(255, 255, 255, 0.1));
		border-radius: 8px;
		padding: 0.75rem 1rem;
		margin-bottom: 1rem;
	}

	.selection-info {
		display: flex;
		align-items: center;
		gap: 0.5rem;
		color: var(--cui-score-elite, #00f3ff);
	}

	.selection-info .material-icons {
		font-size: 1.2rem;
	}

	.count {
		font-size: 0.85rem;
		font-weight: 600;
	}

	.actions {
		display: flex;
		gap: 0.5rem;
	}

	.actions button {
		display: inline-flex;
		align-items: center;
		gap: 0.4rem;
	}

	.actions .material-icons {
		font-size: 1rem;
	}

	.dialog-overlay {
		position: fixed;
		inset: 0;
		background: rgba(0, 0, 0, 0.7);
		display: flex;
		align-items: center;
		justify-content: center;
		z-index: 1000;
	}

	.dialog {
		background: var(--cui-surface-base, #1a1a1a);
		border: 1px solid var(--cui-border-subtle, rgba(255, 255, 255, 0.1));
		border-radius: 12px;
		padding: 1.5rem;
		max-width: 480px;
		width: 90%;
	}

	.dialog h3 {
		margin: 0 0 1rem 0;
		font-size: 1rem;
		font-weight: 800;
		color: var(--cui-text-primary, #fff);
	}

	.form-section {
		display: flex;
		flex-direction: column;
		gap: 0.5rem;
		margin-bottom: 1.25rem;
	}

	.label {
		color: var(--cui-text-secondary, #94a3b8);
		font-size: 0.75rem;
		text-transform: uppercase;
		letter-spacing: 0.08em;
		font-weight: 600;
	}

	.radio-group {
		display: flex;
		flex-direction: column;
		gap: 0.5rem;
	}

	.radio-group label {
		display: flex;
		align-items: center;
		gap: 0.5rem;
		color: var(--cui-text-primary, #fff);
		cursor: pointer;
	}

	.check-row {
		display: flex;
		gap: 0.5rem;
		align-items: center;
		color: var(--cui-text-secondary, #cbd5e1);
		margin: 0.75rem 0;
		cursor: pointer;
	}

	.check-row.danger {
		color: var(--cui-danger-light, #ff6b6b);
	}

	.warning {
		color: var(--cui-text-secondary, #94a3b8);
		font-size: 0.85rem;
		margin: 0 0 0.75rem 0;
	}

	.danger-text {
		color: var(--cui-danger-light, #ff6b6b);
		font-weight: 700;
		font-size: 0.8rem;
		margin: 0.5rem 0;
	}

	.dialog-actions {
		display: flex;
		justify-content: flex-end;
		gap: 0.6rem;
		margin-top: 1.5rem;
	}

	input[type='checkbox'],
	input[type='radio'] {
		width: 18px;
		height: 18px;
		cursor: pointer;
	}
</style>
