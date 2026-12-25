import { createRawSnippet } from 'svelte';
import { render } from 'svelte/server';
import { describe, expect, it } from 'vitest';

import { Button, PrimaryButton } from '@media-set/core-ui';
import primaryButtonRaw from '../../../../../core-ui/src/lib/components/PrimaryButton.svelte?raw';
import buttonRaw from '../../../../../core-ui/src/lib/components/Button.svelte?raw';
import glassCssRaw from '../../../../../core-ui/styles/glass.css?raw';
import moviePageRaw from '../../../routes/movie/[id]/+page.svelte?raw';

const label = createRawSnippet(() => ({
  render: () => '<span>Smart Search</span>',
}));

describe('Core UI PrimaryButton & movie collection-intro port', () => {
  it('renders PrimaryButton with chamfered dot-grid & scan shimmer in button and link modes', () => {
    const btn = render(PrimaryButton, {
      props: { size: 'xl', accent: 'var(--cui-gold)', children: label },
    });
    expect(btn.body).toContain('<button');
    expect(btn.body).toContain('data-variant="primary"');
    expect(btn.body).toContain('flasharr-btn--primary');
    expect(btn.body).toContain('flasharr-btn--xl');
    expect(btn.body).toContain('btn-dots');
    expect(btn.body).toContain('btn-scan');
    expect(btn.body).toContain('var(--cui-gold)');

    const loadingBtn = render(PrimaryButton, {
      props: { loading: true, children: label },
    });
    expect(loadingBtn.body).toContain('aria-busy="true"');
    expect(loadingBtn.body).toContain('u086-dots');
    expect(loadingBtn.body).toContain('disabled');

    const link = render(PrimaryButton, {
      props: { href: '/discover', size: 'sm', children: label },
    });
    expect(link.body).toContain('<a');
    expect(link.body).toContain('href="/discover"');
    expect(link.body).toContain('flasharr-btn--primary');
  });

  it('delegates Button variant="primary" to PrimaryButton while keeping other variants clean', () => {
    const primary = render(Button, { props: { variant: 'primary', children: label } });
    expect(primary.body).toContain('flasharr-btn--primary');
    expect(primary.body).toContain('btn-dots');
    expect(primary.body).toContain('btn-scan');

    for (const variant of ['secondary', 'ghost', 'danger'] as const) {
      const other = render(Button, { props: { variant, children: label } });
      expect(other.body).toContain(`flasharr-btn--${variant}`);
      expect(other.body).not.toContain('btn-dots');
      expect(other.body).not.toContain('btn-scan');
    }
  });

  it('keeps dark-only Obsidian token hygiene and diagonal main collection-intro', () => {
    for (const raw of [primaryButtonRaw, buttonRaw, glassCssRaw]) {
      expect(raw).not.toContain('var(--ux-');
      expect(raw).not.toMatch(/rgba\(\s*0\s*,\s*243\s*,\s*255/i);
      expect(raw).not.toContain('light-dark(');
      expect(raw).not.toContain('prefers-color-scheme: light');
    }
    expect(moviePageRaw).toContain('class="collection-banner glass-panel"');
    expect(moviePageRaw).toContain('PART OF THE COLLECTION');
    expect(moviePageRaw).toContain('>VIEW<');
    expect(moviePageRaw).toContain('calc(100% - 20px) 0%');
    expect(moviePageRaw).not.toMatch(/rgba\(\s*0\s*,\s*243\s*,\s*255/i);
  });
});
