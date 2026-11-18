/**
 * Pure row-range math for the torrents table virtualization.
 *
 * Rows have a fixed pixel height. Given a scroll container's current
 * `scrollTop`, its visible height and the total row count, this returns the
 * slice `[start, end)` of rows to render plus the `offsetTop` at which the
 * slice should be positioned absolutely inside a `totalHeight` spacer.
 *
 * No DOM, no state — safe to unit-test in Node.
 */

export const ROW_HEIGHT = 44;
export const OVERSCAN = 20;

export interface VirtualRangeInput {
	scrollTop: number;
	viewportHeight: number;
	totalRows: number;
	rowHeight?: number;
	overscan?: number;
}

export interface VirtualRange {
	start: number;
	end: number;
	/** Pixel offset for `position: absolute; top:` on the rendered slice. */
	offsetTop: number;
	/** Total height of the scrollable spacer. */
	totalHeight: number;
}

export function virtualRange(input: VirtualRangeInput): VirtualRange {
	const rowHeight = input.rowHeight ?? ROW_HEIGHT;
	const overscan = input.overscan ?? OVERSCAN;
	const totalRows = Math.max(0, Math.floor(input.totalRows));
	if (totalRows === 0 || rowHeight <= 0) {
		return { start: 0, end: 0, offsetTop: 0, totalHeight: 0 };
	}
	const scrollTop = Math.max(0, input.scrollTop);
	const viewportHeight = Math.max(0, input.viewportHeight);
	const visible = viewportHeight > 0 ? Math.ceil(viewportHeight / rowHeight) : 0;
	const firstVisible = Math.floor(scrollTop / rowHeight);
	const start = Math.max(0, firstVisible - overscan);
	const rawEnd = firstVisible + visible + overscan;
	const end = Math.min(totalRows, rawEnd);
	return {
		start,
		end,
		offsetTop: start * rowHeight,
		totalHeight: totalRows * rowHeight
	};
}
