<script lang="ts">
	import { Badge } from '@media-set/core-ui';
	import { torrents } from '$lib/stores/torrents.svelte';
	import { formatSpeed, speedStyles } from '$lib/utils/format';

	const speed = (n: bigint) => formatSpeed(Number(n), speedStyles.torrents);
</script>

<div class="instances-panel" role="region" aria-label="qBittorrent instances">
	<header class="head">
		<h3>
			<span class="material-icons" aria-hidden="true">storage</span>
			Instances
		</h3>
		<a href="/settings" class="manage-link" aria-label="Manage instances in settings">
			<span class="material-icons" aria-hidden="true">settings</span>
		</a>
	</header>

	{#if torrents.instances.length === 0}
		<p class="empty">No instances configured.</p>
	{:else}
		<ul class="list">
			{#each torrents.instances as inst (inst.id)}
				<li class="item">
					<span
						class="dot"
						class:healthy={inst.healthy}
						aria-label={inst.healthy ? 'Healthy' : 'Unhealthy'}
					></span>
					<div class="meta">
						<span class="name">{inst.name}</span>
						<span class="speeds">
							{#if Number(inst.dl_speed) > 0 || Number(inst.ul_speed) > 0}
								↓{speed(inst.dl_speed)} ↑{speed(inst.ul_speed)}
							{:else}
								idle
							{/if}
						</span>
					</div>
					<Badge
						variant={inst.connection_status === 'connected' ? 'success' : 'grey'}
						size="xs"
					>{inst.connection_status || 'unknown'}</Badge
					>
				</li>
			{/each}
		</ul>
	{/if}
</div>

<style>
	.instances-panel {
		display: flex;
		flex-direction: column;
		gap: 0.5rem;
		padding: 0.75rem;
	}

	.head {
		display: flex;
		align-items: center;
		justify-content: space-between;
	}

	.head h3 {
		margin: 0;
		font-size: var(--cui-text-sm);
		font-weight: 700;
		letter-spacing: 0.06em;
		text-transform: uppercase;
		color: var(--cui-text-secondary);
		display: flex;
		align-items: center;
		gap: 0.35rem;
	}

	.manage-link {
		color: var(--cui-text-secondary);
		display: flex;
		min-width: 44px;
		min-height: 44px;
		align-items: center;
		justify-content: center;
		border-radius: var(--cui-radius-sm);
	}

	.manage-link:hover {
		color: var(--cui-text-primary);
		background: var(--cui-surface-hover);
	}

	.empty {
		margin: 0;
		color: var(--cui-text-tertiary);
		font-size: var(--cui-text-sm);
	}

	.list {
		list-style: none;
		margin: 0;
		padding: 0;
		display: flex;
		flex-direction: column;
		gap: 0.35rem;
	}

	.item {
		display: flex;
		align-items: center;
		gap: 0.5rem;
		padding: 0.35rem 0.5rem;
		border-radius: var(--cui-radius-sm);
		background: var(--cui-surface-1);
	}

	.dot {
		width: 8px;
		height: 8px;
		border-radius: 999px;
		background: var(--cui-danger);
		flex: 0 0 8px;
	}

	.dot.healthy {
		background: var(--cui-success);
	}

	.meta {
		flex: 1;
		display: flex;
		flex-direction: column;
		min-width: 0;
	}

	.name {
		color: var(--cui-text-primary);
		font-size: var(--cui-text-sm);
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}

	.speeds {
		color: var(--cui-text-secondary);
		font-size: var(--cui-text-xs);
		font-variant-numeric: tabular-nums;
	}
</style>
