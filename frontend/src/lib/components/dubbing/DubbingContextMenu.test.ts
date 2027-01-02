import { describe, expect, it } from 'vitest';

import contextMenuSrc from './DubbingContextMenu.svelte?raw';
import engineOverridesSrc from './DubbingEngineOverrides.svelte?raw';
import jobModalSrc from './DubbingJobModal.svelte?raw';
import prepStepsSrc from './DubbingPrepSteps.svelte?raw';
import voicePickerSrc from './DubbingVoicePicker.svelte?raw';
import wizardModalSrc from './DubbingWizardModal.svelte?raw';
import settingsCardSrc from '../settings/DubbingSettingsCard.svelte?raw';
import runtimeSettingsModalSrc from './DubbingRuntimeSettingsModal.svelte?raw';
import lucianSelectSrc from '../ui/LucianSelect.svelte?raw';
import lucianSwitchSrc from '../ui/LucianSwitch.svelte?raw';
import dubbingPageSrc from '../../../routes/dubbing/+page.svelte?raw';
import dubbingQueueTableSrc from './DubbingQueueTable.svelte?raw';
import telemetryStripSrc from './DubbingTelemetryStrip.svelte?raw';
import dubbingStoreSrc from '../../stores/dubbing.svelte.ts?raw';
import dubbingApiSrc from '../../api/dubbing.ts?raw';
import libraryItemMenuSrc from '../library/LibraryItemMenu.svelte?raw';
import titleFilesPanelSrc from '../media/TitleFilesPanel.svelte?raw';
import episodeDetailModalSrc from '../media/EpisodeDetailModal.svelte?raw';
import collectionPageSrc from '../../../routes/collection/[id]/+page.svelte?raw';
import librarySeriesPageSrc from '../../../routes/library/series/[id]/+page.svelte?raw';
import libraryMoviePageSrc from '../../../routes/library/movie/[id]/+page.svelte?raw';

const VIETNAMESE_RE =
  /[àáạảãâầấậẩẫăằắặẳẵèéẹẻẽêềếệểễìíịỉĩòóọỏõôồốộổỗơờớợởỡùúụủũưừứựửữỳýỵỷỹđÀÁẠẢÃÂẦẤẬẨẪĂẰẮẶẲẴÈÉẸẺẼÊỀẾỆỂỄÌÍỊỈĨÒÓỌỎÕÔỒỐỘỔỖƠỜỚỢỞỠÙÚỤỦŨƯỪỨỰỬỮỲÝỴỶỸĐ]/;

describe('Dubarr design-system and English copy alignment', () => {
  it('syncs DubbingContextMenu with Downloads Lucian #038 .context-menu.cui-menu', () => {
    expect(contextMenuSrc).toContain('Lucian UX/UI Prompt #038');
    expect(contextMenuSrc).toContain('class="context-menu cui-menu"');
    expect(contextMenuSrc).toContain('computeContextMenuPlacement');
    expect(contextMenuSrc).toContain('use:portal');
    expect(contextMenuSrc).toContain('use:anchorAtPointer');
    expect(contextMenuSrc).toContain('use:menuKeyboard');
    expect(contextMenuSrc).not.toContain('dub-ctx-menu');
    expect(contextMenuSrc).not.toContain('rgba(0, 0, 0, 0.55)');
  });

  it('uses compact bento-card tile + Modal for DubbingSettingsCard and standard Obsidian panels on /dubbing', () => {
    expect(settingsCardSrc).toContain('class="bento-card dubbing-tile"');
    expect(settingsCardSrc).toContain('<Modal');
    expect(settingsCardSrc).toContain('Configure');
    expect(settingsCardSrc).not.toContain('border-left:');

    expect(dubbingPageSrc).toContain('bento-card dp-section');
    expect(dubbingPageSrc).not.toContain('Quick Launch');
    expect(dubbingPageSrc).not.toContain('border-left:');
    expect(dubbingQueueTableSrc).not.toContain('border-left:');

    expect(telemetryStripSrc).toContain('Lucian UX/UI Prompt #426');
    expect(telemetryStripSrc).toContain('u426-cd bento-card');
    expect(telemetryStripSrc).not.toContain('border-left:');
    expect(telemetryStripSrc).not.toContain('light-dark(');
  });

  it('keeps all Dubarr / Dubbing UI surfaces and callsites strictly in English', () => {
    const files: Array<[string, string]> = [
      ['DubbingContextMenu.svelte', contextMenuSrc],
      ['DubbingEngineOverrides.svelte', engineOverridesSrc],
      ['DubbingJobModal.svelte', jobModalSrc],
      ['DubbingPrepSteps.svelte', prepStepsSrc],
      ['DubbingVoicePicker.svelte', voicePickerSrc],
      ['DubbingWizardModal.svelte', wizardModalSrc],
      ['DubbingSettingsCard.svelte', settingsCardSrc],
      ['DubbingRuntimeSettingsModal.svelte', runtimeSettingsModalSrc],
      ['LucianSelect.svelte', lucianSelectSrc],
      ['LucianSwitch.svelte', lucianSwitchSrc],
      ['routes/dubbing/+page.svelte', dubbingPageSrc],
      ['DubbingQueueTable.svelte', dubbingQueueTableSrc],
      ['DubbingTelemetryStrip.svelte', telemetryStripSrc],
      ['dubbing.svelte.ts', dubbingStoreSrc],
      ['dubbing.ts', dubbingApiSrc],
      ['LibraryItemMenu.svelte', libraryItemMenuSrc],
      ['TitleFilesPanel.svelte', titleFilesPanelSrc],
      ['EpisodeDetailModal.svelte', episodeDetailModalSrc],
      ['collection/[id]/+page.svelte', collectionPageSrc],
      ['library/series/[id]/+page.svelte', librarySeriesPageSrc],
      ['library/movie/[id]/+page.svelte', libraryMoviePageSrc],
    ];

    for (const [name, content] of files) {
      expect(VIETNAMESE_RE.test(content), `${name} must not contain Vietnamese UI copy`).toBe(
        false,
      );
    }
  });
});
