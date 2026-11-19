<script lang="ts">
	import { onMount } from 'svelte';
	import { Button } from '@media-set/core-ui';
	import FacetSidebar from '$lib/components/torrents/filters/FacetSidebar.svelte';
	import TextFilter from '$lib/components/torrents/filters/TextFilter.svelte';
	import ColumnMenu from '$lib/components/torrents/table/ColumnMenu.svelte';
	import SelectionBar from '$lib/components/torrents/table/SelectionBar.svelte';
	import TorrentPager from '$lib/components/torrents/table/TorrentPager.svelte';
	import TorrentTable from '$lib/components/torrents/table/TorrentTable.svelte';
	import type { TorrentRowDto } from '$lib/api/generated/TorrentRowDto';
	import { torrents } from '$lib/stores/torrents.svelte';
	import type { ColumnKey } from '$lib/components/torrents/table/columns';

	const DEFAULT_HIDDEN: ColumnKey[] = [
		'num_seeds',
		'num_leechs',
		'ratio',
		'added_on',
		'completion_on',
		'category',
		'tags',
		'save_path',
		'tracker_host'
	];

	let hidden = $state<ReadonlySet<ColumnKey>>(new Set(DEFAULT_HIDDEN));
	let filterDrawer = $state(false);
	let columnMenu = $state(false);

	/** The instance the live view is bound to: the first configured one, or
	 * null until the instance list has loaded. */
	let activeInstance = $state<string | null>(null);

	onMount(() => {
		void torrents.load().then(async () => {
			await torrents.loadInstances();
			activeInstance = torrents.instances[0]?.id ?? null;
			if (activeInstance !== null) torrents.connectLive(activeInstance);
		});
	});

	// Switch the live view when the user narrows to another instance.
	$effect(() => {
		const wanted = torrents.query.instances[0] ?? null;
		if (wanted === activeInstance) return;
		if (wanted === null) {
			torrents.stopLive();
			activeInstance = null;
			return;
		}
		activeInstance = wanted;
		torrents.connectLive(wanted);
	});

	function onSelect(key: string, event: { shiftKey: boolean; ctrlKey: boolean }) {
		if (event.ctrlKey) {
			torrents.toggle(key);
		} else {
			// Without shift/ctrl, replace the selection with just this row.
			torrents.clearSelection();
			torrents.toggle(key);
		}
	}

	function onOpen(_row: TorrentRowDto) {
		// Inspector (M6-5 part B) hooks in here.
	}

	function toggleColumn(key: ColumnKey) {
		const next = new Set(hidden);
		if (next.has(key)) next.delete(key);
		else next.add(key);
		hidden = next;
	}
</script>

<svelte:head>
	<title>Torrents - Flasharr</title>
</svelte:head>

<div class="page">
	<header class="toolbar">
		<div class="toolbar-left">
			<h1 class="title">
				<span class="material-icons" aria-hidden="true">cloud_download</span>
				Torrents
			</h1>
			<span class="total">
				{#if torrents.total !== null}
					{torrents.total} torrent{torrents.total === 1 ? '' : 's'}
				{/if}
			</span>
		</div>

		<div class="toolbar-right">
			<button
				type="button"
				class="icon-btn mobile-only"
				onclick={() => (filterDrawer = !filterDrawer)}
				aria-label="Toggle filters"
				aria-expanded={filterDrawer}
			>
				<span class="material-icons" aria-hidden="true">filter_alt</span>
			</button>
			<div class="text-filter-wrap">
				<TextFilter />
			</div>
			<button
				type="button"
				class="icon-btn"
				onclick={() => (columnMenu = !columnMenu)}
				aria-label="Columns"
				aria-expanded={columnMenu}
			>
				<span class="material-icons" aria-hidden="true">view_column</span>
			</button>
			<button type="button" class="icon-btn" onclick={() => torrents.load()} aria-label="Reload">
				<span class="material-icons" aria-hidden="true">refresh</span>
			</button>
		</div>
	</header>

	<ColumnMenu
		{hidden}
		open={columnMenu}
		multiInstance={torrents.multiInstance}
		onToggle={toggleColumn}
		onClose={() => (columnMenu = false)}
	/>
	{#if columnMenu}
		<button
			type="button"
			class="backdrop menu-backdrop"
			aria-label="Close column menu"
			onclick={() => (columnMenu = false)}
		></button>
	{/if}

	<div class="workspace">
		<aside class="sidebar" class:open={filterDrawer}>
			<FacetSidebar />
		</aside>

		<main class="main">
			{#if torrents.error}
				<div class="error-banner" role="alert">
					<span class="material-icons" aria-hidden="true">error</span>
					<span>{torrents.error}</span>
					<Button variant="ghost" size="sm" onclick={() => torrents.load()}>Retry</Button>
				</div>
			{/if}

			<TorrentTable {hidden} {onSelect} {onOpen} />
			<TorrentPager />
			<SelectionBar />
		</main>
	</div>
</div>

{#if filterDrawer}
	<button
		type="button"
		class="backdrop"
		aria-label="Close filters"
		onclick={() => (filterDrawer = false)}
	></button>
{/if}

<style>
	.page {
		height: 100%;
		display: flex;
		flex-direction: column;
		padding: 1rem 1.25rem;
		gap: 0.75rem;
		min-height: 0;
		overflow-y: auto;
		color: var(--cui-text-primary);
		box-sizing: border-box;
	}

	.toolbar {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 0.75rem;
		flex-wrap: wrap;
	}

	.toolbar-left {
		display: flex;
		align-items: baseline;
		gap: 0.75rem;
	}

	.title {
		margin: 0;
		display: flex;
		align-items: center;
		gap: 0.4rem;
		font-size: var(--cui-text-xl);
		font-weight: 800;
	}

	.total {
		color: var(--cui-text-secondary);
		font-size: var(--cui-text-sm);
	}

	.toolbar-right {
		display: flex;
		align-items: center;
		gap: 0.5rem;
		flex-wrap: wrap;
	}

	.text-filter-wrap {
		min-width: 220px;
		flex: 1;
		max-width: 320px;
	}

	.icon-btn {
		background: var(--cui-surface-1);
		border: 1px solid var(--cui-glass-border);
		border-radius: var(--cui-radius-sm);
		color: var(--cui-text-primary);
		cursor: pointer;
		display: flex;
		align-items: center;
		justify-content: center;
		min-width: 44px;
		min-height: 44px;
	}

	.icon-btn:hover {
		background: var(--cui-surface-hover);
	}

	.workspace {
		display: grid;
		grid-template-columns: 260px 1fr;
		gap: 0.75rem;
		flex: 1;
		min-height: 0;
	}

	.sidebar {
		background: var(--cui-glass);
		border: 1px solid var(--cui-glass-border);
		border-radius: var(--cui-radius-md);
		min-height: 0;
		overflow: hidden;
		display: flex;
		flex-direction: column;
	}

	.main {
		display: flex;
		flex-direction: column;
		gap: 0.75rem;
		min-height: 0;
	}

	.error-banner {
		display: flex;
		align-items: center;
		gap: 0.5rem;
		padding: 0.5rem 0.75rem;
		background: color-mix(in srgb, var(--cui-danger) 15%, transparent);
		border: 1px solid var(--cui-danger);
		border-radius: var(--cui-radius-sm);
		color: var(--cui-text-primary);
	}

	.backdrop {
		position: fixed;
		inset: 0;
		background: color-mix(in srgb, var(--cui-surface-0) 70%, transparent);
		border: 0;
		z-index: 40;
	}

	.menu-backdrop {
		z-index: 1;
	}

	.mobile-only {
		display: none;
	}

	@media (max-width: 1023px) {
		.workspace {
			grid-template-columns: 1fr;
		}

		.sidebar {
			display: none;
			position: fixed;
			top: 0;
			left: 0;
			bottom: 0;
			width: 300px;
			max-width: 85vw;
			z-index: 50;
			border-radius: 0;
		}

		.sidebar.open {
			display: flex;
		}

		.mobile-only {
			display: flex;
		}
	}

	@media (max-width: 720px) {
		.page {
			padding: 0.75rem;
		}

		.text-filter-wrap {
			min-width: 0;
			flex: 1;
			max-width: none;
		}
	}
</style>
