import { render } from 'svelte/server';
import { describe, expect, it } from 'vitest';

import AddDownloadModal from '$lib/components/downloads/add/AddDownloadModal.svelte';
import modalRaw from '$lib/components/downloads/add/AddDownloadModal.svelte?raw';

describe('AddDownloadModal (3-tab main-branch layout)', () => {
  it('renders 3 source tabs and removes the legacy Auto / URL tab', () => {
    const { body } = render(AddDownloadModal, {
      props: { open: true },
    });
    expect(body).toContain('Fshare / Direct');
    expect(body).toContain('Torrent');
    expect(body).toContain('TorBox');
    expect(body).not.toContain('Auto / URL');
    expect(body).toContain('Fshare / Direct URL');
    expect(body).toContain('Queue Download');
  });

  it('uses Lucide icons, Obsidian tokens, and downloadStore without raw fetch', () => {
    expect(modalRaw).not.toContain('material-icons');
    expect(modalRaw).not.toMatch(/rgba\(\s*0\s*,\s*243\s*,\s*255/i);
    expect(modalRaw).not.toMatch(/\bfetch\s*\(/);
  });
});
