<script lang="ts">
	import { Button, Modal } from '@media-set/core-ui';
	import { torrents, type ActOptions, type TorrentAction } from '$lib/stores/torrents.svelte';

	let categoryInput = $state('');
	let tagsInput = $state('');
	let deleteOpen = $state(false);
	let deleteFiles = $state(false);

	const selectionCount = $derived(
		torrents.allMatching
			? torrents.total ?? 0
			: torrents.selected.size
	);

	const label = $derived(
		torrents.allMatching
			? `All ${selectionCount} matching`
			: `${selectionCount} selected`
	);

	const selectedRows = $derived(
		torrents.rows.filter((r) => torrents.selected.has(`${r.instance_id}:${r.hash}`))
	);

	async function run(action: TorrentAction, opts: ActOptions = {}) {
		await torrents.act(action, opts);
	}

	function applyCategory() {
		const value = categoryInput.trim();
		if (!value) return;
		void run('set_category', { category: value });
		categoryInput = '';
	}

	function applyTags() {
		const value = tagsInput
			.split(',')
			.map((t) => t.trim())
			.filter((t) => t.length > 0);
		void run('set_tags', { tags: value });
		tagsInput = '';
	}

	function openDelete(withFiles: boolean) {
		deleteFiles = withFiles;
		deleteOpen = true;
	}

	async function confirmDelete() {
		await run('delete', { delete_files: deleteFiles });
		deleteOpen = false;
	}
</script>

{#if selectionCount > 0}
	<div class="selection-bar" role="toolbar" aria-label="Bulk actions">
		<div class="summary">
			<strong>{label}</strong>
			<button type="button" class="link" onclick={() => torrents.clearSelection()}>
				Clear
			</button>
			{#if !torrents.allMatching}
				<button type="button" class="link" onclick={() => torrents.selectAllMatching()}>
					Select all {torrents.total ?? 0} matching
				</button>
			{/if}
		</div>

		<div class="actions">
			<Button variant="ghost" size="sm" icon="pause" onclick={() => run('pause')} disabled={torrents.busy}>
				Pause
			</Button>
			<Button variant="ghost" size="sm" icon="play_arrow" onclick={() => run('resume')} disabled={torrents.busy}>
				Resume
			</Button>
			<Button variant="ghost" size="sm" icon="fact_check" onclick={() => run('recheck')} disabled={torrents.busy}>
				Recheck
			</Button>

			<label class="inline-picker">
				<span class="material-icons" aria-hidden="true">folder</span>
				<input
					type="text"
					placeholder="Category"
					bind:value={categoryInput}
					onkeydown={(e) => {
						if (e.key === 'Enter') applyCategory();
					}}
					aria-label="Category name"
				/>
				<button
					type="button"
					class="apply"
					onclick={applyCategory}
					disabled={torrents.busy || !categoryInput.trim()}
				>
					Set
				</button>
			</label>

			<label class="inline-picker">
				<span class="material-icons" aria-hidden="true">label</span>
				<input
					type="text"
					placeholder="Tags (comma)"
					bind:value={tagsInput}
					onkeydown={(e) => {
						if (e.key === 'Enter') applyTags();
					}}
					aria-label="Tag list"
				/>
				<button
					type="button"
					class="apply"
					onclick={applyTags}
					disabled={torrents.busy || !tagsInput.trim()}
				>
					Set
				</button>
			</label>

			<Button variant="ghost" size="sm" icon="delete" onclick={() => openDelete(false)} disabled={torrents.busy}>
				Remove
			</Button>
			<Button variant="danger" size="sm" icon="delete_forever" onclick={() => openDelete(true)} disabled={torrents.busy}>
				Delete files
			</Button>
		</div>
	</div>
{/if}

<Modal open={deleteOpen} onClose={() => (deleteOpen = false)} ariaLabel="Delete torrents" accent="var(--cui-danger)" maxWidth="440px">
	{#snippet header()}
		<span class="material-icons danger-icon" aria-hidden="true">delete_forever</span>
		<h2 class="modal-title">
			{deleteFiles ? 'Delete' : 'Remove'} {selectionCount}
			torrent{selectionCount === 1 ? '' : 's'}?
		</h2>
		<button class="close-btn" aria-label="Close" onclick={() => (deleteOpen = false)}>
			<span class="material-icons">close</span>
		</button>
	{/snippet}

	{#if deleteFiles}
		<p class="warning" role="alert">
			Downloaded data will be <strong>permanently deleted</strong>. This cannot be undone.
		</p>
	{:else}
		<p class="muted">Torrents will be removed from qBittorrent. Downloaded files are kept.</p>
	{/if}
	{#if !torrents.allMatching && selectedRows.length > 0}
		<p class="muted">
			{selectedRows.slice(0, 3).map((r) => r.name).join(', ')}{selectedRows.length > 3
				? ` +${selectedRows.length - 3} more`
				: ''}
		</p>
	{/if}
	{#if deleteFiles && !torrents.allMatching && selectedRows.length === 1}
		<p class="muted" style="word-break: break-all">{selectedRows[0].content_path}</p>
	{/if}

	{#snippet footer()}
		<div class="modal-actions">
			<Button variant="ghost" onclick={() => (deleteOpen = false)}>Cancel</Button>
			<Button variant="danger" onclick={confirmDelete} disabled={torrents.busy}>
				{deleteFiles ? 'Delete files' : 'Remove torrent'}
			</Button>
		</div>
	{/snippet}
</Modal>

<style>
	.selection-bar {
		display: flex;
		flex-direction: column;
		gap: 0.5rem;
		padding: 0.6rem 0.75rem;
		background: var(--cui-surface-1);
		border: 1px solid var(--cui-glass-border);
		border-radius: var(--cui-radius-md);
	}

	.summary {
		display: flex;
		align-items: center;
		gap: 0.75rem;
		color: var(--cui-text-primary);
		font-size: var(--cui-text-sm);
	}

	.link {
		background: transparent;
		border: 0;
		color: var(--cui-primary);
		cursor: pointer;
		font: inherit;
		font-size: var(--cui-text-xs);
		text-decoration: underline;
		min-height: 44px;
		padding: 0 0.25rem;
	}

	.actions {
		display: flex;
		flex-wrap: wrap;
		gap: 0.5rem;
		align-items: center;
	}

	.inline-picker {
		display: flex;
		align-items: center;
		gap: 0.25rem;
		background: var(--cui-input-bg);
		border: 1px solid var(--cui-input-border);
		border-radius: var(--cui-radius-sm);
		padding: 0 0.5rem;
		min-height: 44px;
		color: var(--cui-text-secondary);
	}

	.inline-picker:focus-within {
		border-color: var(--cui-input-focus);
	}

	.inline-picker input {
		background: transparent;
		border: 0;
		color: var(--cui-text-primary);
		font: inherit;
		outline: 0;
		min-width: 7rem;
		min-height: 44px;
	}

	.apply {
		background: transparent;
		border: 0;
		color: var(--cui-primary);
		cursor: pointer;
		font: inherit;
		font-weight: 600;
		min-height: 44px;
		min-width: 44px;
		padding: 0 0.5rem;
	}

	.apply:disabled {
		color: var(--cui-text-disabled);
		cursor: not-allowed;
	}

	.danger-icon {
		color: var(--cui-danger);
		font-size: 1.4rem;
	}

	.modal-title {
		margin: 0;
		font-size: var(--cui-text-lg);
	}

	.close-btn {
		background: transparent;
		border: 0;
		color: var(--cui-text-secondary);
		cursor: pointer;
		min-width: 44px;
		min-height: 44px;
		display: flex;
		align-items: center;
		justify-content: center;
	}

	.warning {
		background: color-mix(in srgb, var(--cui-danger) 15%, transparent);
		border: 1px solid var(--cui-danger);
		color: var(--cui-text-primary);
		padding: 0.75rem 1rem;
		border-radius: var(--cui-radius-sm);
	}

	.muted {
		color: var(--cui-text-secondary);
	}

	.modal-actions {
		display: flex;
		justify-content: flex-end;
		gap: 0.5rem;
		width: 100%;
	}
</style>
