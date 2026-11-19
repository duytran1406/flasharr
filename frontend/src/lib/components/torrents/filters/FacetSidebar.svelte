<script lang="ts">
	import { SvelteSet } from 'svelte/reactivity';
	import { torrents, type FacetKind } from '$lib/stores/torrents.svelte';
	import type { FacetValueDto } from '$lib/api/generated/FacetValueDto';
	import type { InstanceFacetDto } from '$lib/api/generated/InstanceFacetDto';
	import { formatSpeed, speedStyles } from '$lib/utils/format';
	import { stateLabel } from '../table/columns';

	interface FacetGroup {
		kind: FacetKind;
		label: string;
		icon: string;
	}

	const GROUPS: FacetGroup[] = [
		{ kind: 'states', label: 'State', icon: 'sync' },
		{ kind: 'categories', label: 'Category', icon: 'folder' },
		{ kind: 'tags', label: 'Tag', icon: 'label' },
		{ kind: 'trackers', label: 'Tracker', icon: 'dns' },
		{ kind: 'instances', label: 'Instance', icon: 'storage' }
	];

	const collapsed = new SvelteSet<FacetKind>();

	function toggle(kind: FacetKind) {
		if (collapsed.has(kind)) collapsed.delete(kind);
		else collapsed.add(kind);
	}

	function items(kind: FacetKind): (FacetValueDto | InstanceFacetDto)[] {
		if (!torrents.facets) return [];
		return torrents.facets[kind];
	}

	function isSelected(kind: FacetKind, value: string): boolean {
		const map: Record<FacetKind, string[]> = {
			states: torrents.query.states,
			categories: torrents.query.categories,
			tags: torrents.query.tags,
			trackers: torrents.query.trackers,
			instances: torrents.query.instances
		};
		return map[kind].includes(value);
	}

	function display(kind: FacetKind, value: string): string {
		return kind === 'states' ? stateLabel(value) : value;
	}

	function isInstance(item: FacetValueDto | InstanceFacetDto): item is InstanceFacetDto {
		return 'healthy' in item;
	}

	function clearAll() {
		void torrents.setQuery({
			states: [],
			categories: [],
			tags: [],
			trackers: [],
			instances: []
		});
	}

	const hasAnyFilter = $derived(
		torrents.query.states.length +
			torrents.query.categories.length +
			torrents.query.tags.length +
			torrents.query.trackers.length +
			torrents.query.instances.length >
			0
	);
</script>

<nav class="facet-sidebar" aria-label="Torrent filters">
	<header class="head">
		<h2>
			<span class="material-icons" aria-hidden="true">filter_alt</span>
			Filters
		</h2>
		{#if hasAnyFilter}
			<button type="button" class="clear-all" onclick={clearAll}>Clear</button>
		{/if}
	</header>

	{#each GROUPS as group (group.kind)}
		{@const rows = items(group.kind)}
		{#if rows.length > 0}
			<section class="group">
				<button
					type="button"
					class="group-head"
					onclick={() => toggle(group.kind)}
					aria-expanded={!collapsed.has(group.kind)}
				>
					<span class="material-icons" aria-hidden="true">{group.icon}</span>
					<span class="group-label">{group.label}</span>
					<span class="chevron" class:collapsed={collapsed.has(group.kind)} aria-hidden="true">›</span>
				</button>
				{#if !collapsed.has(group.kind)}
					<ul class="items">
						{#each rows as item (item.value)}
							{@const selected = isSelected(group.kind, item.value)}
							<li>
								<button
									type="button"
									class="item"
									class:selected
									aria-pressed={selected}
									onclick={() => torrents.toggleFacet(group.kind, item.value)}
								>
									{#if isInstance(item)}
										<span
											class="health-dot"
											class:ok={item.healthy}
											class:bad={!item.healthy}
											aria-hidden="true"
										></span>
									{/if}
									<span class="value">{display(group.kind, item.value)}</span>
									<span class="count">{item.count}</span>
									{#if isInstance(item) && (item.dl_speed > 0 || item.ul_speed > 0)}
										<span class="speeds">
											{formatSpeed(Number(item.dl_speed), speedStyles.torrents)}
											/
											{formatSpeed(Number(item.ul_speed), speedStyles.torrents)}
										</span>
									{/if}
								</button>
							</li>
						{/each}
					</ul>
				{/if}
			</section>
		{/if}
	{/each}
</nav>

<style>
	.facet-sidebar {
		display: flex;
		flex-direction: column;
		gap: 0.5rem;
		overflow-y: auto;
		padding: 0.5rem;
		min-width: 0;
	}

	.head {
		display: flex;
		align-items: center;
		justify-content: space-between;
		padding: 0.25rem 0.25rem 0.5rem;
		border-bottom: 1px solid var(--cui-glass-border);
	}

	.head h2 {
		margin: 0;
		display: flex;
		align-items: center;
		gap: 0.4rem;
		font-size: var(--cui-text-sm);
		text-transform: uppercase;
		letter-spacing: 0.1em;
		color: var(--cui-text-secondary);
	}

	.clear-all {
		background: transparent;
		border: 0;
		color: var(--cui-primary);
		cursor: pointer;
		font-size: var(--cui-text-xs);
		min-height: 44px;
		min-width: 44px;
	}

	.group {
		display: flex;
		flex-direction: column;
	}

	.group-head {
		display: flex;
		align-items: center;
		gap: 0.5rem;
		padding: 0.5rem 0.25rem;
		background: transparent;
		border: 0;
		color: var(--cui-text-primary);
		cursor: pointer;
		font: inherit;
		font-weight: 600;
		min-height: 44px;
		text-align: left;
		width: 100%;
	}

	.group-head:hover {
		background: var(--cui-surface-hover);
	}

	.group-label {
		flex: 1;
	}

	.chevron {
		transition: transform var(--cui-duration-fast, 120ms) var(--cui-ease-standard, ease);
		color: var(--cui-text-tertiary);
	}

	.chevron.collapsed {
		transform: rotate(0deg);
	}

	.chevron:not(.collapsed) {
		transform: rotate(90deg);
	}

	.items {
		list-style: none;
		margin: 0;
		padding: 0;
		display: flex;
		flex-direction: column;
	}

	.item {
		display: flex;
		align-items: center;
		gap: 0.5rem;
		width: 100%;
		padding: 0.5rem 0.5rem 0.5rem 1.5rem;
		background: transparent;
		border: 0;
		color: var(--cui-text-secondary);
		cursor: pointer;
		font: inherit;
		min-height: 44px;
		text-align: left;
		border-radius: var(--cui-radius-sm);
	}

	.item:hover {
		background: var(--cui-surface-hover);
		color: var(--cui-text-primary);
	}

	.item.selected {
		background: var(--cui-surface-selected);
		color: var(--cui-text-primary);
	}

	.value {
		flex: 1;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	.count {
		font-variant-numeric: tabular-nums;
		color: var(--cui-text-tertiary);
		font-size: var(--cui-text-xs);
	}

	.speeds {
		font-size: var(--cui-text-xs);
		color: var(--cui-text-tertiary);
		font-variant-numeric: tabular-nums;
	}

	.health-dot {
		width: 8px;
		height: 8px;
		border-radius: 999px;
		flex-shrink: 0;
	}

	.health-dot.ok {
		background: var(--cui-success);
		box-shadow: 0 0 6px var(--cui-success);
	}

	.health-dot.bad {
		background: var(--cui-danger);
		box-shadow: 0 0 6px var(--cui-danger);
	}
</style>
