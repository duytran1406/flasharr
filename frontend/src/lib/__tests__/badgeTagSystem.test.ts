import { describe, expect, it } from 'vitest';
import {
  downloadStatusBadge,
  dubbingStatusBadge,
  libraryStatusBadge,
  mediaKindBadge,
  sourceBadge,
  systemStatusBadge,
  typeBadgeTone,
} from '@media-set/core-ui';
import badgeRaw from '../../../../core-ui/src/lib/components/Badge.svelte?raw';
import tagRaw from '../../../../core-ui/src/lib/components/Tag.svelte?raw';
import downloadsTableRaw from '../components/downloads/DownloadsTable.svelte?raw';
import downloadsLeafRaw from '../components/downloads/DownloadsTableLeafRow.svelte?raw';
import dubbingQueueRaw from '../components/dubbing/DubbingQueueTable.svelte?raw';
import stremioRaw from '../components/settings/StremioAddonsSettings.svelte?raw';

describe('Closed Badge & Tag design system', () => {
  it('keeps MIXED identical between Source and Download Status (no green+red clash)', () => {
    const srcMixed = sourceBadge('mixed');
    const stMixed = downloadStatusBadge('MIXED');
    expect(srcMixed.tone).toBe('accent');
    expect(stMixed.tone).toBe('accent');
    expect(srcMixed.label).toBe('MIXED');
    expect(stMixed.label).toBe('MIXED');
  });

  it('resolves all 6 closed semantic badge domains consistently', () => {
    expect(sourceBadge('fshare')).toEqual({ tone: 'primary', label: 'FSHARE' });
    expect(sourceBadge('debrid', { instant: true })).toEqual({
      tone: 'success',
      label: 'TB INSTANT',
    });
    expect(sourceBadge('torrent')).toEqual({ tone: 'warning', label: 'TORRENT' });

    expect(downloadStatusBadge('DOWNLOADING')).toEqual({
      tone: 'primary',
      label: 'DOWNLOADING',
      dot: true,
    });
    expect(downloadStatusBadge('FAILED')).toEqual({
      tone: 'danger',
      label: 'FAILED',
      dot: true,
    });
    expect(downloadStatusBadge('COMPLETED')).toEqual({
      tone: 'success',
      label: 'COMPLETED',
    });

    expect(libraryStatusBadge('on_disk')).toEqual({ tone: 'success', label: 'ON DISK' });
    expect(libraryStatusBadge('missing')).toEqual({ tone: 'warning', label: 'MISSING' });
    expect(libraryStatusBadge('blocklisted')).toEqual({ tone: 'danger', label: 'BLOCKLISTED' });

    expect(dubbingStatusBadge('vietdub_mkv')).toEqual({
      tone: 'success',
      label: 'VIETDUB MKV',
    });
    expect(dubbingStatusBadge('dub_review')).toEqual({
      tone: 'warning',
      label: 'DUB REVIEW',
      dot: true,
    });

    expect(mediaKindBadge('movie')).toEqual({ tone: 'primary', label: 'MOVIE' });
    expect(mediaKindBadge('series')).toEqual({ tone: 'accent', label: 'SERIES' });
    expect(mediaKindBadge('collection')).toEqual({ tone: 'gold', label: 'COLLECTION' });
    expect(typeBadgeTone('collection')).toBe('gold');

    expect(systemStatusBadge('live')).toEqual({ tone: 'success', label: 'LIVE', dot: true });
    expect(systemStatusBadge('viewer')).toEqual({ tone: 'info', label: 'VIEWER' });
    expect(systemStatusBadge('fail_closed')).toEqual({ tone: 'danger', label: 'FAIL-CLOSED' });
  });

  it('keeps Badge (chamfered signal) and Tag (rounded pill) visually distinct', () => {
    expect(badgeRaw).toContain('clip-path: polygon(');
    expect(badgeRaw).toContain('text-transform: uppercase;');
    expect(badgeRaw).toContain('var(--cui-tone-${resolvedTone}-bg)');

    expect(tagRaw).toContain('border-radius: var(--cui-radius-full);');
    expect(tagRaw).toContain('text-transform: none;');
    expect(tagRaw).not.toContain('clip-path:');
  });

  it('prevents legacy ad-hoc badge clashes from returning', () => {
    expect(downloadsTableRaw).not.toContain('source-label--fshare');
    expect(downloadsTableRaw).not.toContain('status-badge-v2');
    expect(downloadsLeafRaw).not.toContain('source-label--fshare');
    expect(dubbingQueueRaw).not.toContain(':global(.cui-badge)');
    expect(dubbingQueueRaw).not.toContain('status-badge-v2');
    expect(stremioRaw).not.toContain('color="#9966CC"');
  });
});
