import { describe, expect, it } from 'vitest';
import subtitleModalSrc from '../subtitles/SubtitleModal.svelte?raw';
import aiGenTabSrc from '../subtitles/SubtitleAiGenerateTab.svelte?raw';
import syncBannerSrc from '../subtitles/SubtitleBibleSyncBanner.svelte?raw';
import archivePanelSrc from '../subtitles/TitleSubtitleArchivePanel.svelte?raw';
import statusPillSrc from './TitleBibleStatusPill.svelte?raw';
import wizardSrc from './DubbingWizardModal.svelte?raw';
import bibleStepSrc from './DubbingBibleStep.svelte?raw';
import voicesBiblePanelSrc from './DubbingVoicesBiblePanel.svelte?raw';
import jobModalSrc from './DubbingJobModal.svelte?raw';
import titlesApiSrc from '$lib/api/dubbing/titles.ts?raw';
import endpointsApiSrc from '$lib/api/dubbing/endpoints.ts?raw';
import layoutSrc from '../../../routes/+layout.svelte?raw';
import movieDetailSrc from '../../../routes/library/movie/[id]/+page.svelte?raw';
import seriesDetailSrc from '../../../routes/library/series/[id]/+page.svelte?raw';
import titleFilesPanelSrc from '../media/TitleFilesPanel.svelte?raw';

describe('Flasharr Subtitle & Dubbing Modals — Dubarr v8.2 Contract (6 PO Decisions)', () => {
  it('enforces 0 native <select> elements across all v8.2 dubbing & subtitle components', () => {
    const files: Array<[string, string]> = [
      ['SubtitleModal.svelte', subtitleModalSrc],
      ['SubtitleAiGenerateTab.svelte', aiGenTabSrc],
      ['SubtitleBibleSyncBanner.svelte', syncBannerSrc],
      ['TitleSubtitleArchivePanel.svelte', archivePanelSrc],
      ['TitleBibleStatusPill.svelte', statusPillSrc],
      ['DubbingWizardModal.svelte', wizardSrc],
      ['DubbingBibleStep.svelte', bibleStepSrc],
      ['DubbingVoicesBiblePanel.svelte', voicesBiblePanelSrc],
      ['DubbingJobModal.svelte', jobModalSrc],
    ];
    for (const [name, src] of files) {
      expect(src, `${name} must not contain native <select>`).not.toMatch(/<select[\s>]/i);
    }
  });

  it('Decision #1: keeps 2 separate modals sharing TitleBibleStatusPill & TitleSubtitleArchivePanel with non-stacking handover', () => {
    expect(subtitleModalSrc).toContain('TitleBibleStatusPill');
    expect(subtitleModalSrc).toContain('TitleSubtitleArchivePanel');
    expect(voicesBiblePanelSrc).toContain('TitleBibleStatusPill');
    expect(voicesBiblePanelSrc).toContain('TitleSubtitleArchivePanel');

    // Single root modal ownership in +layout.svelte (zero duplicate mounts, zero stacked <dialog>s)
    expect(layoutSrc).toContain('<SubtitleModal');
    expect(layoutSrc).toContain('<DubbingJobModal');
    expect(layoutSrc).toContain('<DubbingWizardModal');
    expect(layoutSrc).toContain("dubbingStore.activeSurface === 'subtitle'");
    expect(layoutSrc).toContain("dubbingStore.activeSurface === 'tracker'");
    expect(wizardSrc).toContain("wizardModalVisible = $derived(dubbingStore.activeSurface === 'wizard')");
    expect(wizardSrc).toContain('open={wizardModalVisible}');
    expect(wizardSrc).toContain('dubbingStore.openSubtitleHub(');
    expect(wizardSrc).toContain('runPreflight(enableSegmentDbLookup)');
    expect(wizardSrc).toContain('embedded');
    expect(wizardSrc).toContain('Done (Subtitles Only)');
    expect(wizardSrc).not.toContain('<DubbingJobModal');
    expect(titleFilesPanelSrc).not.toContain('<SubtitleModal');
    expect(movieDetailSrc).not.toContain('<SubtitleModal');
    expect(seriesDetailSrc).not.toContain('<SubtitleModal');
    expect(aiGenTabSrc).not.toContain('DubbingJobModal');
  });

  it('Decision #2: Tab 1 shows non-blocking 1-click Evolve Bible banner after downloading .vi.srt (no auto LLM call)', () => {
    expect(subtitleModalSrc).toContain('SubtitleBibleSyncBanner');
    expect(subtitleModalSrc).toContain('showSyncBanner = true');
    expect(syncBannerSrc).toContain('Evolve Bible');
    expect(syncBannerSrc).toContain('Later');
    expect(syncBannerSrc).toContain('evolveDubbingTitle');
  });

  it('Decision #3: Step 2 Wizard is Bible & Glossaries BEFORE Step 3 Casting, with new-title auto-init & existing-title 0-token cache + Evolve (+M)', () => {
    const bibleIdx = wizardSrc.indexOf("{ id: 'context', label: 'Context & Bible' }");
    const subIdx = wizardSrc.indexOf("{ id: 'subtitles', label: 'Subtitles' }");
    const castingIdx = wizardSrc.indexOf("{ id: 'casting', label: 'Dub: Casting (Optional)' }");
    expect(bibleIdx).toBeGreaterThan(-1);
    expect(subIdx).toBeGreaterThan(-1);
    expect(castingIdx).toBeGreaterThan(-1);
    expect(bibleIdx).toBeLessThan(subIdx);
    expect(subIdx).toBeLessThan(castingIdx);

    expect(wizardSrc).toContain('loadBibleForStep2');
    expect(wizardSrc).toContain('seriesBibleFromCache = true');
    expect(wizardSrc).toContain('seriesBibleTokensUsed = 0');
    expect(bibleStepSrc).toContain('Evolve (+{unminedViCount} new VI)');
  });

  it('Decision #4: Tab 2 AI Generate defaults to 1 episode with Season missing VI toggle + empty-state CTA from Tab 1', () => {
    expect(subtitleModalSrc).toContain("activeTab = 'ai'");
    expect(aiGenTabSrc).toContain("scopeMode = $state<'single' | 'season'>('single')");
    expect(aiGenTabSrc).toContain('ai-scope-single');
    expect(aiGenTabSrc).toContain('ai-scope-season');
    expect(aiGenTabSrc).toContain('evolveDubbingTitle');
    expect(aiGenTabSrc).toContain('generateDubbingSubtitles');
    expect(aiGenTabSrc).toContain('LucianSelect');
  });

  it('Decision #5: Step 4 Wizard clearly shows Mandatory Archived VI SRT + export_vi_srt = true by default via LucianSwitch', () => {
    expect(wizardSrc).toContain('let exportViSrt = $state(true)');
    expect(wizardSrc).toContain('Archived VI SRT (Mandatory)');
    expect(wizardSrc).toContain('LucianSwitch');
    expect(wizardSrc).toContain('bind:checked={exportViSrt}');
  });

  it('Decision #6: Exposes Wave 0 Approve SRT API, Archive Panel button, and Job Modal Download VI SRT + Approve SRT for Bible', () => {
    expect(titlesApiSrc).toContain('/subtitles/${entryId}/approve');
    expect(titlesApiSrc).toContain('approveDubbingTitleSubtitle');
    expect(titlesApiSrc).toContain('evolveDubbingTitle');
    expect(titlesApiSrc).toContain('fetchDubbingTitleSubtitles');
    expect(endpointsApiSrc).toContain('downloadJobArchivedViSrt');
    expect(endpointsApiSrc).toContain('generateDubbingSubtitles');

    expect(archivePanelSrc).toContain('Approve SRT for Bible');
    expect(archivePanelSrc).toContain('approveDubbingTitleSubtitle');
    expect(jobModalSrc).toContain('Gate 0:');
    expect(jobModalSrc).toContain('Download VI SRT');
    expect(jobModalSrc).toContain('Approve SRT for Bible');
  });
});
