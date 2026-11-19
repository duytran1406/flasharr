import { describe, expect, it } from 'vitest';
import type { TorrentFileDto } from '$lib/api/generated/TorrentFileDto';
import { buildFileTree, PRIORITY_LABELS } from './fileTree';

function file(
	index: number,
	name: string,
	priority: number,
	size: number,
	progress = 0
): TorrentFileDto {
	return {
		index,
		name,
		size: BigInt(size),
		progress,
		priority,
		availability: 0
	};
}

describe('buildFileTree', () => {
	it('returns empty array for no files', () => {
		expect(buildFileTree([])).toEqual([]);
	});

	it('flat files become top-level nodes', () => {
		const tree = buildFileTree([file(0, 'a.mkv', 1, 1000), file(1, 'b.mkv', 1, 500)]);
		expect(tree).toHaveLength(2);
		expect(tree[0].name).toBe('a.mkv');
		expect(tree[1].name).toBe('b.mkv');
		expect(tree[0].isFolder).toBe(false);
	});

	it('groups files into folders by path segments', () => {
		const tree = buildFileTree([
			file(0, 'show/s01/e01.mkv', 1, 1000),
			file(1, 'show/s01/e02.mkv', 1, 1000),
			file(2, 'show/s02/e01.mkv', 6, 500)
		]);
		expect(tree).toHaveLength(1);
		expect(tree[0].name).toBe('show');
		expect(tree[0].isFolder).toBe(true);
		expect(tree[0].children).toHaveLength(2);
		const s01 = tree[0].children!.find((c) => c.name === 's01');
		expect(s01?.children).toHaveLength(2);
	});

	it('rollup computes folder size as sum of children', () => {
		const tree = buildFileTree([
			file(0, 'folder/a', 1, 100),
			file(1, 'folder/b', 1, 200)
		]);
		expect(tree[0].size).toBe(300);
	});

	it('rollup computes weighted progress', () => {
		const tree = buildFileTree([
			file(0, 'folder/a', 1, 100, 1),
			file(1, 'folder/b', 1, 100, 0)
		]);
		expect(tree[0].progress).toBe(0.5);
	});

	it('uniform priority rolls up to that value', () => {
		const tree = buildFileTree([
			file(0, 'folder/a', 7, 100),
			file(1, 'folder/b', 7, 100)
		]);
		expect(tree[0].priority).toBe(7);
	});

	it('mixed priority rolls up to -1', () => {
		const tree = buildFileTree([
			file(0, 'folder/a', 1, 100),
			file(1, 'folder/b', 7, 100)
		]);
		expect(tree[0].priority).toBe(-1);
		expect(PRIORITY_LABELS[-1]).toBe('Mixed');
	});

	it('priority labels cover all enum values', () => {
		expect(PRIORITY_LABELS[0]).toBe('Skip');
		expect(PRIORITY_LABELS[1]).toBe('Normal');
		expect(PRIORITY_LABELS[6]).toBe('High');
		expect(PRIORITY_LABELS[7]).toBe('Maximum');
	});
});
