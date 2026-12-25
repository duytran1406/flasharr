import { render } from 'svelte/server';
import { describe, expect, it } from 'vitest';

import DotGridBackground from '$lib/components/layout/DotGridBackground.svelte';
import dotGridRaw from '$lib/components/layout/DotGridBackground.svelte?raw';

describe('DotGridBackground (#363)', () => {
  it('keeps MIT license header and dark-only styling rules', () => {
    expect(dotGridRaw).toContain('Lucian UX/UI Prompt #363');
    expect(dotGridRaw).toContain('MIT License (c) 2026 Seokwoooo');
    expect(dotGridRaw).toContain('https://lucianlabs.dev/uxui-prompt/#363');
    expect(dotGridRaw).not.toContain('light-dark(');
    expect(dotGridRaw).not.toContain('prefers-color-scheme: light');
    expect(dotGridRaw).not.toContain('[data-theme="light"]');
  });

  it('renders a decorative fixed canvas hidden from assistive tech', () => {
    const { body } = render(DotGridBackground);
    expect(body).toContain('class="ux u363');
    expect(body).toContain('aria-hidden="true"');
    expect(body).toContain('<canvas');
    expect(body).toContain('u363-cv');
  });
});
