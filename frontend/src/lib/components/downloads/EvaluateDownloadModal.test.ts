import { describe, expect, it } from 'vitest';
import type { AcquisitionDto } from '$lib/api/generated/AcquisitionDto';
import { acquisitionToTask } from '$lib/stores/downloads.svelte';

function baseDto(overrides: Partial<AcquisitionDto> = {}): AcquisitionDto {
  return {
    id: 'acq-1',
    origin: 'ui',
    title: 'Spidey S03E27E28 1080p WEB-DL.mkv',
    state: 'failed',
    source: { kind: 'debrid_item', display: 'https://torrentio.strem.fun/…' },
    progress: {
      done_bytes: 1_071_576_180,
      total_bytes: 1_071_576_180,
      bytes_per_sec: 0,
      percent: 100,
      eta_seconds: null,
    },
    files: [
      {
        name: 'Spidey S03E27E28 1080p WEB-DL.mkv',
        size_bytes: 1_071_576_180,
        placed_path: null,
      },
    ],
    error: null,
    created_at: 1_798_130_539_509,
    updated_at: 1_798_172_099_573,
    step_index: 0,
    step_total: 1,
    fallback_reason: null,
    batch_id: 'media:tv:404491',
    batch_name: 'Spidey and His Amazing Friends',
    needs_evaluation: false,
    ...overrides,
  };
}

describe('acquisitionToTask needs_evaluation mapping', () => {
  it('propagates explicit needs_evaluation flag from backend DTO', () => {
    const task = acquisitionToTask(baseDto({ needs_evaluation: true }));
    expect(task.needs_evaluation).toBe(true);
  });

  it('infers needs_evaluation for legacy failed already-exists error messages', () => {
    const task = acquisitionToTask(
      baseDto({
        needs_evaluation: false,
        error: {
          class: 'invalid',
          message:
            '/data/media/tv/Spidey and His Amazing Friends (2021)/Season 3/Spidey and His Amazing Friends (2021) - S03E27.mkv already exists.',
        },
      }),
    );
    expect(task.needs_evaluation).toBe(true);
  });

  it('does not flag unrelated failures for evaluation', () => {
    const task = acquisitionToTask(
      baseDto({
        needs_evaluation: false,
        error: {
          class: 'permanent',
          message: 'The provider returned a placeholder video.',
        },
      }),
    );
    expect(task.needs_evaluation).toBe(false);
  });
});
