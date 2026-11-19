<script lang="ts">
	import type { TorrentFileDto } from '$lib/api/generated/TorrentFileDto';
	import { formatBytes, byteStyles } from '$lib/utils/format';
	import { buildFileTree, PRIORITY_LABELS, type FileNode } from './fileTree';

	interface Props {
		files: TorrentFileDto[];
		loading: boolean;
		error: string;
	}

	let { files, loading, error }: Props = $props();

	const tree = $derived(buildFileTree(files));

	function priorityTone(priority: number): string {
		if (priority === 0) return 'skip';
		if (priority === 7) return 'max';
		if (priority === 6) return 'high';
		if (priority === -1) return 'mixed';
		return 'normal';
	}

	function size(n: number): string {
		return formatBytes(n, byteStyles.torrents);
	}

	function percent(progress: number): number {
		return Math.round(Math.max(0, Math.min(1, progress)) * 100);
	}
</script>

{#if loading}
	<p class="state">Loading files…</p>
{:else if error}
	<p class="state error">{error}</p>
{:else if files.length === 0}
	<p class="state">No files reported.</p>
{:else}
	<ul class="tree" role="tree" aria-label="Torrent files">
		{#each tree as node (node.path)}
			{@render row(node, 0)}
		{/each}
	</ul>
{/if}

{#snippet row(node: FileNode, depth: number)}
	<li role="treeitem" aria-expanded={node.isFolder ? true : undefined} aria-level={depth + 1}>
		<div class="line" style="padding-left: {depth * 1.1 + 0.4}rem">
			<span class="material-icons icon" aria-hidden="true">
				{node.isFolder ? 'folder' : 'description'}
			</span>
			<span class="name" title={node.path}>{node.name}</span>
			<span class="prio {priorityTone(node.priority)}">{PRIORITY_LABELS[node.priority]}</span>
			<span class="size">{size(node.size)}</span>
			<span class="pct">{percent(node.progress)}%</span>
		</div>
		{#if node.isFolder && node.children?.length}
			<ul role="group">
				{#each node.children as child (child.path)}
					{@render row(child, depth + 1)}
				{/each}
			</ul>
		{/if}
	</li>
{/snippet}

<style>
	.tree {
		list-style: none;
		margin: 0;
		padding: 0;
	}

	.tree ul {
		list-style: none;
		margin: 0;
		padding: 0;
	}

	.line {
		display: flex;
		align-items: center;
		gap: 0.4rem;
		min-height: 36px;
		padding-right: 0.5rem;
		font-size: var(--cui-text-sm);
		color: var(--cui-text-primary);
		border-bottom: 1px solid var(--cui-glass-border);
	}

	.icon {
		font-size: 1rem;
		color: var(--cui-text-secondary);
		flex: 0 0 auto;
	}

	.name {
		flex: 1;
		min-width: 0;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	.prio {
		font-size: var(--cui-text-xs);
		padding: 0.1rem 0.35rem;
		border-radius: var(--cui-radius-sm);
		background: var(--cui-surface-2);
		color: var(--cui-text-secondary);
	}

	.prio.skip {
		color: var(--cui-text-tertiary);
	}

	.prio.high {
		color: var(--cui-warning);
	}

	.prio.max {
		color: var(--cui-primary);
	}

	.prio.mixed {
		color: var(--cui-text-tertiary);
	}

	.size,
	.pct {
		font-variant-numeric: tabular-nums;
		color: var(--cui-text-secondary);
		white-space: nowrap;
	}

	.state {
		margin: 0;
		padding: 1rem;
		color: var(--cui-text-secondary);
		font-size: var(--cui-text-sm);
	}

	.state.error {
		color: var(--cui-danger);
	}
</style>
