<script lang="ts">
	import { Button } from '@media-set/core-ui';
	import { torrents } from '$lib/stores/torrents.svelte';

	const pageCount = $derived(
		torrents.total === null ? 0 : Math.max(1, Math.ceil(torrents.total / torrents.query.limit))
	);
	const currentPage = $derived(
		torrents.total === null ? 0 : Math.floor(torrents.query.offset / torrents.query.limit) + 1
	);
	const atEnd = $derived(
		torrents.total === null || torrents.query.offset + torrents.query.limit >= torrents.total
	);
</script>

<footer class="pagination">
	<span class="order-toggle">
		<button
			type="button"
			class:active={torrents.query.order === 'desc'}
			onclick={() => torrents.setQuery({ order: 'desc' })}
			aria-label="Newest first"
		>↓</button>
		<button
			type="button"
			class:active={torrents.query.order === 'asc'}
			onclick={() => torrents.setQuery({ order: 'asc' })}
			aria-label="Oldest first"
		>↑</button>
	</span>
	<span class="page-info">
		{#if torrents.total !== null}Page {currentPage} of {pageCount}{/if}
	</span>
	<div class="page-nav">
		<Button
			variant="ghost"
			size="sm"
			icon="chevron_left"
			onclick={() => torrents.prevPage()}
			disabled={torrents.query.offset === 0}
			title="Previous page"
		/>
		<Button
			variant="ghost"
			size="sm"
			icon="chevron_right"
			onclick={() => torrents.nextPage()}
			disabled={atEnd}
			title="Next page"
		/>
	</div>
</footer>

<style>
	.pagination {
		display: flex;
		align-items: center;
		justify-content: flex-end;
		gap: 1rem;
		padding: 0.25rem 0.5rem;
		color: var(--cui-text-secondary);
		font-size: var(--cui-text-sm);
	}

	.order-toggle,
	.page-nav {
		display: flex;
		gap: 0.25rem;
	}

	.order-toggle button {
		background: transparent;
		border: 1px solid var(--cui-glass-border);
		border-radius: var(--cui-radius-sm);
		color: var(--cui-text-secondary);
		cursor: pointer;
		min-width: 44px;
		min-height: 44px;
		font-size: var(--cui-text-base);
	}

	.order-toggle button.active {
		background: var(--cui-surface-selected);
		color: var(--cui-text-primary);
	}
</style>
