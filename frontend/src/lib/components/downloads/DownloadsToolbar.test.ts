import { render } from 'svelte/server';
import { describe, expect, it, vi } from 'vitest';

import DownloadsToolbar from '$lib/components/downloads/DownloadsToolbar.svelte';

describe('DownloadsToolbar', () => {
  it('renders all 5 toolbar controls as icon-only primary buttons with accent colors', () => {
    const { body } = render(DownloadsToolbar, {
      props: {
        connectionText: 'Live',
        connected: true,
        onAddDownload: vi.fn(),
        onResumeAll: vi.fn(),
        onPauseAll: vi.fn(),
        onRefresh: vi.fn(),
        visibleColumns: new Set(['Filename', 'Source', 'Status']),
        onToggleColumn: vi.fn(),
        searchQuery: '',
      },
    });

    expect(body).not.toContain('<span>Add Download</span>');
    expect(body).toContain('aria-label="Add download"');
    expect(body).toContain('aria-label="Resume all"');
    expect(body).toContain('aria-label="Pause all"');
    expect(body).toContain('aria-label="Refresh downloads"');
    expect(body).toContain('aria-label="Download columns"');
    expect(body).toContain('aria-haspopup="menu"');

    const primaryIconMatches = body.match(/flasharr-btn--primary[^>]*flasharr-btn--icon/g) ?? [];
    expect(primaryIconMatches).toHaveLength(5);

    expect(body).toContain('u027');
    expect(body).toContain('aria-label="Search downloads"');
    expect(body).toContain('aria-expanded="false"');

    expect(body).toContain('--btn-accent: var(--cui-primary)');
    expect(body).toContain('--btn-accent: var(--cui-secondary)');
    expect(body).toContain('--btn-accent: var(--cui-warning)');
    expect(body).toContain('--btn-accent: var(--cui-info)');
    expect(body).toContain('--btn-accent: var(--cui-accent)');
  });
});
