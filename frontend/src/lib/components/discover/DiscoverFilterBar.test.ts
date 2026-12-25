import { describe, expect, it } from 'vitest';

import filterBarSrc from './DiscoverFilterBar.svelte?raw';
import activeFiltersRowSrc from './ActiveFiltersRow.svelte?raw';
import { isStaleChunkError } from '../../../hooks.client';

describe('DiscoverFilterBar Bento genre dropdown & stacking', () => {
  it('uses chamfered Bento grid, main-branch tints, and single-line labels without mid-word wrapping', () => {
    expect(filterBarSrc).toContain('bento-grid');
    expect(filterBarSrc).toContain('getGenreTint');
    expect(filterBarSrc).toContain('getGenreBentoSpan');
    expect(filterBarSrc).toContain('white-space: nowrap;');
    expect(filterBarSrc).not.toContain('overflow-wrap: anywhere;');
    expect(filterBarSrc).toContain('clip-path: var(--cui-chamfer-md);');
    expect(filterBarSrc).toContain('clip-path: var(--cui-chamfer-xs);');
    expect(filterBarSrc).toContain('Lucian UX/UI Prompt #019');
  });

  it('layers .filter-bar above .active-filters-row so tags never overlap open dropdowns', () => {
    expect(filterBarSrc).toContain('z-index: 2;');
    expect(activeFiltersRowSrc).toContain('position: relative;');
    expect(activeFiltersRowSrc).toContain('z-index: 1;');
  });
});

describe('hooks.client stale chunk detection', () => {
  it('detects dynamic import and HTML MIME mismatch errors', () => {
    expect(
      isStaleChunkError(
        new TypeError(
          'Failed to fetch dynamically imported module: https://flasharr.blavkbeav.com/_app/immutable/nodes/17.DgxDEs16.js',
        ),
      ),
    ).toBe(true);
    expect(isStaleChunkError('Importing a module script failed.')).toBe(true);
    expect(
      isStaleChunkError(
        new Error(
          'Failed to load module script: Expected a JavaScript-or-Wasm module script but the server responded with a MIME type of "text/html".',
        ),
      ),
    ).toBe(true);
  });

  it('ignores normal runtime errors', () => {
    expect(isStaleChunkError(new Error('Network request timed out'))).toBe(false);
    expect(isStaleChunkError(null)).toBe(false);
    expect(isStaleChunkError(undefined)).toBe(false);
  });
});
