import { describe, expect, it } from 'vitest';
import { OVERSCAN, ROW_HEIGHT, virtualRange } from './virtualRange';

describe('virtualRange', () => {
	it('renders a bounded slice of a 10k-row list', () => {
		const range = virtualRange({ scrollTop: 5000 * ROW_HEIGHT, viewportHeight: 600, totalRows: 10000 });
		expect(range.totalHeight).toBe(10000 * ROW_HEIGHT);
		// Visible rows plus at most 2*OVERSCAN, never the whole list.
		expect(range.end - range.start).toBeLessThanOrEqual(Math.ceil(600 / ROW_HEIGHT) + 2 * OVERSCAN);
		expect(range.end - range.start).toBeLessThan(100);
		expect(range.start).toBeGreaterThanOrEqual(5000 - OVERSCAN);
		expect(range.end).toBeLessThanOrEqual(5000 + Math.ceil(600 / ROW_HEIGHT) + OVERSCAN);
	});

	it('clamps at the top: start is 0 and offsetTop is 0', () => {
		const range = virtualRange({ scrollTop: 0, viewportHeight: 600, totalRows: 10000 });
		expect(range.start).toBe(0);
		expect(range.offsetTop).toBe(0);
		expect(range.end).toBe(Math.ceil(600 / ROW_HEIGHT) + OVERSCAN);
	});

	it('clamps at the bottom: end never exceeds totalRows', () => {
		const range = virtualRange({ scrollTop: 10000 * ROW_HEIGHT, viewportHeight: 600, totalRows: 10000 });
		expect(range.end).toBe(10000);
		expect(range.start).toBeLessThan(10000);
		expect(range.offsetTop).toBe(range.start * ROW_HEIGHT);
	});

	it('handles negative or degenerate input without crashing', () => {
		expect(virtualRange({ scrollTop: -50, viewportHeight: -1, totalRows: 10 })).toMatchObject({
			start: 0,
			end: 10,
			offsetTop: 0
		});
		expect(virtualRange({ scrollTop: 0, viewportHeight: 600, totalRows: 0 })).toMatchObject({
			start: 0,
			end: 0,
			totalHeight: 0
		});
	});

	it('honours custom row height and overscan', () => {
		const range = virtualRange({
			scrollTop: 10 * 30,
			viewportHeight: 90,
			totalRows: 100,
			rowHeight: 30,
			overscan: 2
		});
		expect(range.start).toBe(8);
		expect(range.end).toBe(15);
		expect(range.offsetTop).toBe(240);
	});

	it('keeps the visible rows inside the rendered slice', () => {
		const scrollTop = 1234 * ROW_HEIGHT + 10;
		const range = virtualRange({ scrollTop, viewportHeight: 800, totalRows: 10000 });
		const firstVisible = Math.floor(scrollTop / ROW_HEIGHT);
		expect(range.start).toBeLessThanOrEqual(firstVisible);
		expect(range.end).toBeGreaterThan(firstVisible);
	});
});
