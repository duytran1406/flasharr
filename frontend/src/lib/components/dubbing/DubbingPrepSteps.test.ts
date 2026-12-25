import { render } from 'svelte/server';
import { describe, expect, it } from 'vitest';

import DubbingPrepSteps from './DubbingPrepSteps.svelte';
import prepStepsSrc from './DubbingPrepSteps.svelte?raw';

describe('DubbingPrepSteps (#454)', () => {
  it('renders 5 preparation steps with aria-current on the active step and live status', () => {
    const html = render(DubbingPrepSteps, {
      props: {
        steps: [
          {
            id: 'scope',
            label: 'Scan Scope & Media Tracks',
            state: 'done',
            result: '1 file',
            tone: 'mint',
          },
          {
            id: 'subtitle',
            label: 'Check & Fetch Subtitles (VI/EN)',
            state: 'done',
            result: 'VI (subdl)',
            tone: 'mint',
          },
          {
            id: 'roster',
            label: 'Sync Roster & Vibi Voices',
            state: 'run',
            detail: 'Loading…',
          },
          { id: 'analyze', label: 'Analyze Audio & Translate Dialogue', state: 'wait' },
          { id: 'casting', label: 'Recommend Voices & Build Review', state: 'wait' },
        ],
        done: false,
        elapsedSeconds: 4,
      },
    }).body;

    expect(html).toContain('Scan Scope &amp; Media Tracks');
    expect(html).toContain('1 file');
    expect(html).toContain('data-s="done"');
    expect(html).toContain('data-s="run"');
    expect(html).toContain('aria-current="step"');
    expect(html).toContain('role="status"');
    expect(html).toContain('4s');
    expect(html).not.toContain('is-done');
  });

  it('renders is-done summary and enables retry button keyboard focus when completed/failed', () => {
    const html = render(DubbingPrepSteps, {
      props: {
        steps: [
          { id: 'scope', label: 'Scan Scope', state: 'done', result: '1 file' },
          { id: 'subtitle', label: 'Subtitles', state: 'error', result: 'Error', tone: 'danger' },
        ],
        done: true,
        failed: true,
        doneLabel: 'Ready for review',
        failedLabel: 'Preparation interrupted',
        elapsedSeconds: 9,
        canRetry: true,
        onRetry: () => {},
      },
    }).body;

    expect(html).toContain('is-done');
    expect(html).toContain('is-fail');
    expect(html).toContain('Preparation interrupted');
    expect(html).toContain('tabindex="0"');
  });

  it('preserves dark-only tokens and prefers-reduced-motion support', () => {
    expect(prepStepsSrc).toContain('Lucian UX/UI Prompt #454');
    expect(prepStepsSrc).toContain('prefers-reduced-motion: reduce');
    expect(prepStepsSrc).not.toContain('data-theme="light"');
    expect(prepStepsSrc).not.toContain('prefers-color-scheme: light');
    expect(prepStepsSrc).not.toContain('light-dark(');
  });
});
