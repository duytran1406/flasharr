import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { describe, expect, it } from 'vitest';
import {
  buildPhaseChunks,
  computeThroughputMetrics,
} from './dubbingManagementHelpers';

const ROOT = resolve(process.cwd());
const readSrc = (rel: string) => readFileSync(resolve(ROOT, rel), 'utf8');

describe('Wave 3 P2 Dubarr UI Upgrade', () => {
  const navRailSrc = readSrc('src/lib/components/dubbing/DubbingNavRail.svelte');
  const stickyBarSrc = readSrc('src/lib/components/dubbing/DubbingStickyTelemetryBar.svelte');
  const cueStudioSrc = readSrc('src/lib/components/dubbing/DubbingCueStudio.svelte');
  const queueTableSrc = readSrc('src/lib/components/dubbing/DubbingQueueTable.svelte');
  const queueTableCss = readSrc('src/lib/components/dubbing/DubbingQueueTable.css');
  const pageSrc = readSrc('src/routes/dubbing/+page.svelte');

  it('enforces zero native <select> tags across all Wave 3 dubbing files', () => {
    for (const [name, src] of [
      ['DubbingNavRail.svelte', navRailSrc],
      ['DubbingStickyTelemetryBar.svelte', stickyBarSrc],
      ['DubbingCueStudio.svelte', cueStudioSrc],
      ['DubbingQueueTable.svelte', queueTableSrc],
      ['routes/dubbing/+page.svelte', pageSrc],
    ] as const) {
      expect(src, `${name} must not contain native <select>`).not.toContain('<select');
    }
  });

  it('provides horizontal accessible tablist with all 5 sections (no nested sidebar)', () => {
    expect(navRailSrc).toContain('role="tablist"');
    expect(navRailSrc).toContain('role="tab"');
    expect(navRailSrc).toContain('aria-selected={isActive}');
    expect(navRailSrc).not.toContain('width: 240px');
    expect(navRailSrc).not.toContain('<aside');
    expect(navRailSrc).toContain('Queue');
    expect(navRailSrc).toContain('Cue Studio');
    expect(navRailSrc).toContain('Voices & Series Bible');
    expect(navRailSrc).toContain('Telemetry');
    expect(navRailSrc).toContain('Settings');
    expect(pageSrc).toContain('role="tabpanel"');
  });

  it('renders sticky 64px telemetry strip with eps/hr, cues/min, GPU/VRAM, Governor, and SSE status', () => {
    expect(stickyBarSrc).toContain('position: sticky');
    expect(stickyBarSrc).toContain('height: 64px');
    expect(stickyBarSrc).toContain('eps/hr');
    expect(stickyBarSrc).toContain('cues/min');
    expect(stickyBarSrc).toContain('5-Pool slot utilization');
    expect(stickyBarSrc).toContain('GPU');
    expect(stickyBarSrc).toContain('Gov');
    expect(stickyBarSrc).toContain('SSE Live');
    expect(stickyBarSrc).toContain('SSE Reconnecting');
    expect(stickyBarSrc).toContain('SSE Offline');
  });

  it('builds 8-segment phase chunks (Probe|Sep|ASR|Diar|LLM|TTS|Mix|Pub)', () => {
    const chunks = buildPhaseChunks({ status: 'diarizing' });
    expect(chunks.map((c) => c.code)).toEqual([
      'Probe',
      'Sep',
      'ASR',
      'Diar',
      'LLM',
      'TTS',
      'Mix',
      'Pub',
    ]);
    expect(chunks.map((c) => c.state)).toEqual([
      'done',
      'done',
      'done',
      'active',
      'pending',
      'pending',
      'pending',
      'pending',
    ]);
    expect(queueTableCss).toContain('grid-template-columns: repeat(8, minmax(0, 1fr))');
  });

  it('computes throughput metrics from explicit health stats or recent completed jobs', () => {
    const explicit = computeThroughputMetrics([], {
      status: 'ok',
      stats: { eps_per_hr: 4.5, cues_per_min: 18.2 },
    } as never);
    expect(explicit).toEqual({ epsPerHr: 4.5, cuesPerMin: 18.2 });

    const nowIso = new Date().toISOString();
    const derived = computeThroughputMetrics(
      [
        {
          id: 'b1',
          title: 'Show',
          scope: 'season',
          jobs: [
            { id: 'j1', status: 'completed', updated_at: nowIso, dub_cue_count: 120 },
            { id: 'j2', status: 'published', updated_at: nowIso, dub_cue_count: 60 },
          ],
        } as never,
      ],
      null,
    );
    expect(derived).toEqual({ epsPerHr: 2, cuesPerMin: 3 });
  });

  it('integrates wavesurfer.js safely with fallback and 1-click resynth in DubbingCueStudio', () => {
    expect(cueStudioSrc).toContain("import('wavesurfer.js')");
    expect(cueStudioSrc).toContain('dcs-wave-fallback');
    expect(cueStudioSrc).toContain('LucianSelect');
    expect(cueStudioSrc).toContain('LucianPillTabs');
    expect(cueStudioSrc).toContain('1-Click Resynth');
    expect(cueStudioSrc).toContain('ORIGINAL');
    expect(cueStudioSrc).toContain('DUB (VI)');
  });

  it('wires NavRail, StickyTelemetryBar, LucianDetailDrawer, and DubbingCueStudio into /dubbing', () => {
    expect(pageSrc).toContain('DubbingNavRail');
    expect(pageSrc).toContain('DubbingStickyTelemetryBar');
    expect(pageSrc).toContain('LucianDetailDrawer');
    expect(pageSrc).toContain('DubbingCueStudio');
    expect(pageSrc).toContain('dubbingStore.connectionState');
  });
});
