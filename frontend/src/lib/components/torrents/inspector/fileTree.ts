/**
 * Pure helper: builds a folder rollup tree from a flat file list (spec §8).
 * Tri-state priority: if all children share one priority, parent shows it;
 * otherwise -1 (Mixed). Priority enum matches libtorrent:
 * 0=skip, 1=normal, 6=high, 7=max.
 */

import type { TorrentFileDto } from '$lib/api/generated/TorrentFileDto';

export const PRIORITY_LABELS: Record<number, string> = {
	[-1]: 'Mixed',
	0: 'Skip',
	1: 'Normal',
	6: 'High',
	7: 'Maximum'
};

export interface FileNode {
	name: string;
	path: string;
	isFolder: boolean;
	index?: number;
	/** Size in bytes; converted from BigInt at build time for safe arithmetic. */
	size: number;
	progress: number;
	priority: number;
	children?: FileNode[];
}

export function buildFileTree(files: TorrentFileDto[]): FileNode[] {
	const root: FileNode = {
		name: '',
		path: '',
		isFolder: true,
		size: 0,
		progress: 0,
		priority: -1,
		children: []
	};
	for (const file of files) {
		const parts = file.name.split('/');
		let node = root;
		let pathSoFar = '';
		for (let i = 0; i < parts.length; i++) {
			const part = parts[i];
			pathSoFar = pathSoFar ? `${pathSoFar}/${part}` : part;
			if (i === parts.length - 1) {
				node.children!.push({
					name: part,
					path: pathSoFar,
					isFolder: false,
					index: file.index,
					size: Number(file.size),
					progress: file.progress,
					priority: file.priority
				});
			} else {
				let folder = node.children!.find((c) => c.isFolder && c.name === part);
				if (!folder) {
					folder = {
						name: part,
						path: pathSoFar,
						isFolder: true,
						size: 0,
						progress: 0,
						priority: -1,
						children: []
					};
					node.children!.push(folder);
				}
				node = folder;
			}
		}
	}
	rollup(root);
	return root.children ?? [];
}

function rollup(node: FileNode): { size: number; progress: number; priority: number } {
	if (!node.isFolder) {
		return { size: node.size, progress: node.progress, priority: node.priority };
	}
	let size = 0;
	let weighted = 0;
	let first: number | null = null;
	let mixed = false;
	for (const child of node.children ?? []) {
		const r = rollup(child);
		size += r.size;
		weighted += r.size * r.progress;
		if (first === null) first = r.priority;
		else if (!mixed && r.priority !== first) mixed = true;
	}
	node.size = size;
	node.progress = size > 0 ? weighted / size : 0;
	node.priority = mixed ? -1 : (first ?? -1);
	return { size: node.size, progress: node.progress, priority: node.priority };
}
