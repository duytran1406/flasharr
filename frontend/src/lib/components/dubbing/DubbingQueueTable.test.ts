import { render } from 'svelte/server';
import { describe, expect, it, vi } from 'vitest';
import type { DubbingBatchRecord } from '$lib/api/dubbing';
import type { UserResponse } from '$lib/api/generated/UserResponse';
import DubbingQueueTable from './DubbingQueueTable.svelte';
import DubbingJobModal from './DubbingJobModal.svelte';
import DubbingCueReviewModal from './DubbingCueReviewModal.svelte';
import DubbingTelemetryStrip from './DubbingTelemetryStrip.svelte';
import queueTableSrc from './DubbingQueueTable.svelte?raw';
import jobModalSrc from './DubbingJobModal.svelte?raw';
import cueReviewSrc from './DubbingCueReviewModal.svelte?raw';
import layoutSrc from '../../../routes/+layout.svelte?raw';
import holdBtnSrc from '$lib/components/ui/HoldToConfirmButton.svelte?raw';
import { authStore } from '$lib/stores/auth.svelte';
import { dubbingStore } from '$lib/stores/dubbing.svelte';
import {
  buildDubbingQueueRows,
  formatBatchBreakdown,
  formatDubbingPaginationSummary,
  formatRelativeTime,
  formatSourceFileName,
  sortDubbingQueueRows,
} from './dubbingManagementHelpers';

function baseProps(batches: DubbingBatchRecord[], overrides: Record<string, unknown> = {}) {
  return {
    batches,
    loading: false,
    filter: 'all' as const,
    search: '',
    expandedBatches: new Set<string>(),
    liveByJobId: {},
    onFilterChange: vi.fn(),
    onSearchChange: vi.fn(),
    onToggleBatch: vi.fn(),
    onExpandAll: vi.fn(),
    onCollapseAll: vi.fn(),
    onOpenDetail: vi.fn(),
    onApproveJob: vi.fn(),
    onApproveBatch: vi.fn(),
    onReviewCues: vi.fn(),
    onCancelJob: vi.fn(),
    onRetryJob: vi.fn(),
    onReconcileTts: vi.fn(),
    onDeleteJob: vi.fn(),
    onCancelBatch: vi.fn(),
    onDeleteBatch: vi.fn(),
    ...overrides,
  };
}

describe('DubbingQueueTable redesign & hold-to-confirm safety', () => {
  it('enforces hold-to-confirm for cancel/delete and removes cryptic empty Square icon', () => {
    expect(queueTableSrc).toContain('HoldToConfirmButton');
    expect(queueTableSrc).toContain('LucianPagination');
    expect(queueTableSrc).toContain('LucianSelect');
    expect(queueTableSrc).not.toContain('<Square');
    expect(queueTableSrc).not.toContain('<select');
    expect(queueTableSrc).not.toContain('border-left:');

    expect(jobModalSrc).toContain('HoldToConfirmButton');
    expect(jobModalSrc).not.toContain('<Square');
    expect(jobModalSrc).not.toContain('<select');

    // HoldToConfirmButton must abort on drag-away and block dblclick bubbling
    expect(holdBtnSrc).toContain('onpointermove');
    expect(holdBtnSrc).toContain('ondblclick');
    expect(holdBtnSrc).toContain('releasePointerCapture');
  });

  it('renders Hold to Cancel on active jobs, Hold to Delete on terminal jobs, and rich table metadata', () => {
    const batches: DubbingBatchRecord[] = [
      {
        id: 'b-active',
        title: 'Dune Part Two',
        scope: 'movie',
        input_source: 'flasharr',
        jobs: [
          {
            id: 'job-active-1',
            label: 'Dune Part Two (2024)',
            status: 'synthesizing',
            progress: 0.64,
            credits: 840,
            dub_cue_count: 320,
            speaker_count: 8,
            checkpoints: ['stems', 'asr', 'diarize', 'translate'],
            source_path: '/data/media/movies/Dune.Part.Two.2024.2160p.mkv',
            message: 'Synthesizing cue 205/320',
            updated_at: new Date(Date.now() - 120_000).toISOString(),
            elapsed_seconds: 245,
          },
        ],
      },
      {
        id: 'b-done',
        title: 'Spirited Away',
        scope: 'movie',
        input_source: 'manual',
        jobs: [
          {
            id: 'job-done-1',
            label: 'Spirited Away (2001)',
            status: 'published',
            progress: 1,
            credits: 500,
            actual_credits: 482,
            output_video: '/data/media/movies/Spirited.Away.2001.mkv',
            source_path: '/data/media/movies/Spirited.Away.2001.mkv',
            updated_at: new Date(Date.now() - 3_600_000).toISOString(),
          },
        ],
      },
      {
        id: 'b-failed',
        title: 'Failed Clip',
        scope: 'episode',
        input_source: 'flasharr',
        jobs: [
          {
            id: 'job-failed-1',
            label: 'S01E05 Broken Subtitles',
            status: 'failed',
            failed_at_step: 'transcribing',
            resumable_from_step: 'transcribing',
            error: 'No text subtitles found; retry with enable_asr=true',
          },
        ],
      },
    ];

    const { body } = render(DubbingQueueTable, { props: baseProps(batches) });

    // 6 V6.3.0 lifecycle tabs with live counts
    expect(body).toContain('Active');
    expect(body).toContain('Waiting');
    expect(body).toContain('Paused / Action');
    expect(body).toContain('Completed');
    expect(body).toContain('Failed');

    // Typed pool badge + 8-segment phase progress strip
    expect(body).toContain('TTS_SYNTH');
    expect(body).toContain('Probe');
    expect(body).toContain('Sep');
    expect(body).toContain('ASR');
    expect(body).toContain('Diar');
    expect(body).toContain('LLM');
    expect(body).toContain('TTS');
    expect(body).toContain('Mix');
    expect(body).toContain('Pub');

    // Human-readable stage badges (not raw snake_case)
    expect(body).toContain('TTS Synth');
    expect(body).toContain('Published');
    expect(body).toContain('Failed');

    // Rich row info: step counter, checkpoints, message, filename, output format, error, credits
    expect(body).toContain('Step 7/9');
    expect(body).toContain('4 checkpoints');
    expect(body).toContain('Synthesizing cue 205/320');
    expect(body).toContain('Dune.Part.Two.2024.2160p.mkv');
    expect(body).toContain('MKV');
    expect(body).toContain('482');
    expect(body).toContain('~840');
    expect(body).toContain('4m 05s');
    expect(body).toContain('No text subtitles found');

    // Clear Details button + compact icon-only Hold-to-Confirm destructive controls
    expect(body).toContain('Details');
    expect(body).toContain('u003-btn');
    expect(body).toContain('is-icon-only');
    expect(body).toContain('is-warning');
    expect(body).toContain('aria-label="Hold to cancel Dune Part Two (2024)"');
    expect(body).toContain('aria-label="Hold to delete Spirited Away (2001)"');
    expect(body).not.toContain('<span>Hold to Cancel</span>');
    expect(body).not.toContain('<span>Hold to Delete</span>');

    // Pagination footer with LucianSelect + LucianPagination
    expect(body).toContain('Showing 1–3 of 3 jobs');
    expect(body).toContain('8 / page');
    expect(body).toContain('Page 1 of 1');
  });

  it('renders batch status breakdown, hold-to-cancel batch, and multi-page pagination cleanly', () => {
    const batches: DubbingBatchRecord[] = Array.from({ length: 10 }, (_, idx) => ({
      id: `b-${idx + 1}`,
      title: `Episode Batch ${idx + 1}`,
      scope: 'movie',
      jobs: [
        {
          id: `j-${idx + 1}`,
          label: `Movie ${idx + 1}`,
          status: idx === 0 ? 'synthesizing' : 'completed',
          progress: idx === 0 ? 0.5 : 1,
        },
      ],
    }));
    batches[1] = {
      id: 'b-season',
      title: 'Andor Season 1',
      scope: 'season',
      input_source: 'flasharr',
      jobs: [
        { id: 'andor-1', label: 'S01E01', status: 'completed', progress: 1 },
        { id: 'andor-2', label: 'S01E02', status: 'awaiting_approval', progress: 0.55 },
        { id: 'andor-3', label: 'S01E03', status: 'demucs', progress: 0.2 },
      ],
    };

    const { body } = render(DubbingQueueTable, { props: baseProps(batches) });

    expect(body).toContain('Showing 1–10 of 10 items (12 jobs)');
    expect(body).toContain('Page 1 of 1');
    expect(body).toContain('Andor Season 1');
    expect(body).toContain('1 running');
    expect(body).toContain('1 action');
    expect(body).toContain('1 done');
    expect(body).toContain('aria-label="Hold to cancel batch Andor Season 1"');
    expect(body).toContain('is-icon-only');
    expect(body).not.toContain('<span>Hold to Cancel Batch</span>');
  });

  it('hides mutating actions in viewer read-only mode while preserving Details', () => {
    const batches: DubbingBatchRecord[] = [
      {
        id: 'b-ro',
        title: 'Viewer Test',
        scope: 'movie',
        jobs: [{ id: 'j-ro', label: 'Viewer Movie', status: 'synthesizing', progress: 0.4 }],
      },
    ];

    const { body } = render(DubbingQueueTable, {
      props: baseProps(batches, { readOnly: true }),
    });

    expect(body).toContain('Viewer Movie');
    expect(body).toContain('Details');
    expect(body).not.toContain('u003-btn');
    expect(body).not.toContain('Hold to cancel Viewer Movie');
  });

  it('renders honest empty states for empty queue, filter mismatch, and search mismatch', () => {
    const empty = render(DubbingQueueTable, { props: baseProps([]) });
    expect(empty.body).toContain('Queue empty.');
    expect(empty.body).toContain('Showing 0 jobs');

    const withJob: DubbingBatchRecord[] = [
      {
        id: 'b-1',
        title: 'Solo',
        scope: 'movie',
        jobs: [{ id: 'j-1', label: 'Solo', status: 'completed' }],
      },
    ];
    const noMatchSearch = render(DubbingQueueTable, {
      props: baseProps(withJob, { search: 'nonexistent-xyz' }),
    });
    expect(noMatchSearch.body).toContain('No matching jobs');
    expect(noMatchSearch.body).toContain('Clear search');

    const noMatchFilter = render(DubbingQueueTable, {
      props: baseProps(withJob, { filter: 'paused_action' }),
    });
    expect(noMatchFilter.body).toContain('No paused / action dubbing jobs.');
    expect(noMatchFilter.body).toContain('Show all');
  });

  it('keeps Hold to Cancel label intact when Approve is in-flight and shows Cancelling only for cancel', () => {
    const batches: DubbingBatchRecord[] = [
      {
        id: 'b-rec',
        title: 'Recheck Ep',
        scope: 'episode',
        jobs: [{ id: 'j-rec', label: 'Recheck Ep', status: 'needs_auto_recheck', progress: 0.5 }],
      },
    ];

    const duringApprove = render(DubbingQueueTable, {
      props: baseProps(batches, {
        busyIds: new Set(['j-rec']),
        busyActions: new Map([['j-rec', 'approve']]),
      }),
    });
    expect(duringApprove.body).toContain('aria-label="Hold to cancel Recheck Ep"');
    expect(duringApprove.body).not.toContain('Cancelling…');
    expect(duringApprove.body).not.toContain('u003-spin');

    const duringCancel = render(DubbingQueueTable, {
      props: baseProps(batches, {
        busyIds: new Set(['j-rec']),
        busyActions: new Map([['j-rec', 'cancel']]),
      }),
    });
    expect(duringCancel.body).toContain('aria-label="Cancelling…"');
    expect(duringCancel.body).toContain('aria-busy="true"');
    expect(duringCancel.body).toContain('u003-spin');
  });

  it('ranks active running -> action needed -> waiting -> paused -> terminal (created_at DESC) by default', () => {
    const rows = buildDubbingQueueRows(
      [
        { id: 'b-mix', title: 'Mixing Job', jobs: [{ id: 'j-mix', label: 'Mixing Job', status: 'mixing' }] },
        { id: 'b-syn', title: 'Synth Job', jobs: [{ id: 'j-syn', label: 'Synth Job', status: 'synthesizing' }] },
        { id: 'b-gpu', title: 'GPU Wait Job', jobs: [{ id: 'j-gpu', label: 'GPU Wait Job', status: 'needs_gpu' }] },
        { id: 'b-pub', title: 'Publish Recheck', jobs: [{ id: 'j-pub', label: 'Publish Recheck', status: 'needs_publish_recheck' }] },
        { id: 'b-q', title: 'Queued TTS', jobs: [{ id: 'j-q', label: 'Queued TTS', status: 'queued_tts' }] },
        { id: 'b-held', title: 'Held Job', jobs: [{ id: 'j-held', label: 'Held Job', status: 'held' }] },
      ],
      'all',
      '',
    ).rows;
    expect(sortDubbingQueueRows(rows, 'status', 'asc').map((r) => r.key)).toEqual([
      'job:j-syn',
      'job:j-mix',
      'job:j-pub',
      'job:j-gpu',
      'job:j-q',
      'job:j-held',
    ]);
  });

  it('renders HoldToConfirmButton for cancel and delete inside DubbingJobModal footer and hides them for viewers', () => {
    dubbingStore.reset();
    authStore.user = null;
    dubbingStore.selectedDetailJobId = 'job-modal-1';
    dubbingStore.selectedJobDetail = {
      id: 'job-modal-1',
      title: 'Modal Hold Test',
      status: 'awaiting_approval',
      progress: 0.5,
    };
    const { body } = render(DubbingJobModal, {
      props: { open: true, onClose: vi.fn() },
    });
    expect(body).toContain('Hold to Cancel');
    expect(body).toContain('Hold to Delete');
    expect(body).toContain('u003-btn');

    const viewerUser: UserResponse = { id: 2, username: 'viewer', role: 'viewer' };
    authStore.user = viewerUser;
    try {
      const viewerRender = render(DubbingJobModal, {
        props: { open: true, onClose: vi.fn() },
      });
      expect(viewerRender.body).not.toContain('Hold to Cancel');
      expect(viewerRender.body).not.toContain('Hold to Delete');
    } finally {
      authStore.user = null;
    }
  });

  it('hides mutating approval, recovery, and inline resume controls for viewers while keeping status and errors readable', () => {
    const viewerUser: UserResponse = { id: 2, username: 'viewer', role: 'viewer' };

    try {
      // 1. awaiting_approval state
      dubbingStore.reset();
      dubbingStore.selectedDetailJobId = 'job-viewer-approval';
      dubbingStore.selectedJobDetail = {
        id: 'job-viewer-approval',
        title: 'Viewer Approval Episode',
        status: 'awaiting_approval',
        progress: 0.55,
        unknown_count: 4,
        review_item_count: 2,
        recheck_reasons: ['4 UNKNOWN speaker cues exceed threshold'],
        recommended_fallback_voice: {
          voice_id: 'voice-rec-1',
          voice_name: 'Minh Tuan',
          provider: 'vibi',
          source: 'prosody',
        },
        gate_info: {
          title: 'Speaker approval needed',
          cause: 'Unmatched speakers require operator selection.',
        },
      };

      // Non-viewer sees interactive approval card and Wizard back button when provided
      authStore.user = null;
      const operatorApproval = render(DubbingJobModal, {
        props: { open: true, onBackToWizard: vi.fn(), onClose: vi.fn() },
      });
      expect(operatorApproval.body).toContain('Wizard');
      expect(operatorApproval.body).toContain('u455-c');
      expect(operatorApproval.body).toContain('Approve with Recommended Fallback');
      expect(operatorApproval.body).toContain('Keep Original for UNKNOWN');
      expect(operatorApproval.body).toContain('Fallback voice');

      // Viewer sees read-only gate status and zero mutating controls (including no Wizard back button)
      authStore.user = viewerUser;
      const viewerApproval = render(DubbingJobModal, {
        props: { open: true, onBackToWizard: vi.fn(), onClose: vi.fn() },
      });
      expect(viewerApproval.body).toContain('jm-readonly-gate');
      expect(viewerApproval.body).toContain('Speaker approval needed');
      expect(viewerApproval.body).toContain('Unmatched speakers require operator selection.');
      expect(viewerApproval.body).toContain('4 UNKNOWN speaker cues exceed threshold');
      expect(viewerApproval.body).not.toContain('>Wizard<');
      expect(viewerApproval.body).not.toContain('u455-c');
      expect(viewerApproval.body).not.toContain('Approve with Recommended Fallback');
      expect(viewerApproval.body).not.toContain('Keep Original for UNKNOWN');
      expect(viewerApproval.body).not.toContain('Fallback voice');
      expect(viewerApproval.body).not.toContain('u454-resume-btn');
      expect(viewerApproval.body).not.toContain('↻ Resume');
      expect(viewerApproval.body).not.toContain('Hold to Cancel');
      expect(viewerApproval.body).not.toContain('Hold to Delete');
      expect(viewerApproval.body).not.toContain('Hot Remix');

      // 1b. awaiting_approval without gate_info, with hard blockers + reasons + activeError simultaneously
      dubbingStore.reset();
      dubbingStore.selectedDetailJobId = 'job-viewer-approval-combo';
      dubbingStore.selectedJobDetail = {
        id: 'job-viewer-approval-combo',
        title: 'Viewer Approval Combo',
        status: 'awaiting_approval',
        progress: 0.55,
        recheck_hard_blockers: ['Diarization confidence below 0.60'],
        recheck_reasons: ['2 UNKNOWN speakers remain'],
        error: 'Secondary provider warning attached',
      };
      authStore.user = viewerUser;
      const viewerApprovalCombo = render(DubbingJobModal, {
        props: { open: true, onClose: vi.fn() },
      });
      expect(viewerApprovalCombo.body).not.toContain('Awaiting approval: Awaiting Approval');
      expect(viewerApprovalCombo.body).toMatch(/<strong[^>]*>Awaiting Approval<\/strong>/);
      expect(viewerApprovalCombo.body).toContain('Diarization confidence below 0.60');
      expect(viewerApprovalCombo.body).toContain('2 UNKNOWN speakers remain');
      expect(viewerApprovalCombo.body).toContain('Secondary provider warning attached');
      expect(viewerApprovalCombo.body).toContain('jm-error-box');

      // 2. needs_tts_reconciliation state (exposes both recovery card and inline step resume for operators)
      dubbingStore.reset();
      dubbingStore.selectedDetailJobId = 'job-viewer-reconcile';
      dubbingStore.selectedJobDetail = {
        id: 'job-viewer-reconcile',
        title: 'Viewer Reconcile Episode',
        status: 'needs_tts_reconciliation',
        progress: 0.65,
        failed_at_step: 'synthesizing',
        resumable_from_step: 'synthesizing',
        checkpoints: ['stems', 'asr', 'diarize', 'translate', 'tts_partial'],
        error: 'Provider timeout during TTS synthesis',
        stage_log: [{ stage: 'synthesizing', progress: 0.65, message: 'Timeout on cue 42' }],
      };

      // Non-viewer sees recovery card + inline resume button on TTS Synth step
      authStore.user = null;
      const operatorReconcile = render(DubbingJobModal, {
        props: { open: true, onClose: vi.fn() },
      });
      expect(operatorReconcile.body).toContain('u455-c');
      expect(operatorReconcile.body).toContain('Reconcile TTS &amp; Resume');
      expect(operatorReconcile.body).toContain('Resume Selected');
      expect(operatorReconcile.body).toContain('Restart from step');
      expect(operatorReconcile.body).toContain('u454-resume-btn');
      expect(operatorReconcile.body).toContain('↻ Resume');

      // Viewer sees read-only recovery status, error, and kept checkpoints with zero mutating controls
      authStore.user = viewerUser;
      const viewerReconcile = render(DubbingJobModal, {
        props: { open: true, onClose: vi.fn() },
      });
      expect(viewerReconcile.body).toContain('jm-readonly-gate');
      expect(viewerReconcile.body).toContain('is-recovery');
      expect(viewerReconcile.body).toContain('Provider timeout during TTS synthesis');
      expect(viewerReconcile.body).toContain('Kept checkpoints:');
      expect(viewerReconcile.body).toContain('TTS Cache ✓');
      expect(viewerReconcile.body).not.toContain('u455-c');
      expect(viewerReconcile.body).not.toContain('Reconcile TTS &amp; Resume');
      expect(viewerReconcile.body).not.toContain('Resume Selected');
      expect(viewerReconcile.body).not.toContain('Restart from step');
      expect(viewerReconcile.body).not.toContain('u454-resume-btn');
      expect(viewerReconcile.body).not.toContain('↻ Resume');
      expect(viewerReconcile.body).not.toContain('Hold to Cancel');
      expect(viewerReconcile.body).not.toContain('Hold to Delete');

      // 3. Remaining recovery/gated statuses in viewer mode (failed, cancelled, needs_media_recheck, needs_publish_recheck, needs_gpu)
      const otherRecoveryCases: Array<{
        status: string;
        expectedHeading: string;
        expectedClass: string;
        expectedRole: string;
        error?: string;
      }> = [
        {
          status: 'failed',
          expectedHeading: 'Recovery required: Failed',
          expectedClass: 'is-recovery',
          expectedRole: 'role="alert"',
          error: 'FFmpeg mux failed',
        },
        {
          status: 'cancelled',
          expectedHeading: 'Job Cancelled',
          expectedClass: 'is-neutral',
          expectedRole: 'role="status"',
        },
        {
          status: 'needs_media_recheck',
          expectedHeading: 'Recovery required: Media Recheck',
          expectedClass: 'is-recovery',
          expectedRole: 'role="alert"',
          error: 'No text subtitles found',
        },
        {
          status: 'needs_publish_recheck',
          expectedHeading: 'Recovery required: Publish Recheck',
          expectedClass: 'is-recovery',
          expectedRole: 'role="alert"',
          error: 'Target directory read-only',
        },
        {
          status: 'needs_gpu',
          expectedHeading: 'Waiting for GPU',
          expectedClass: 'is-info',
          expectedRole: 'role="status"',
        },
      ];

      for (const tc of otherRecoveryCases) {
        dubbingStore.reset();
        dubbingStore.selectedDetailJobId = `job-viewer-${tc.status}`;
        dubbingStore.selectedJobDetail = {
          id: `job-viewer-${tc.status}`,
          title: `Viewer ${tc.status}`,
          status: tc.status,
          failed_at_step: 'synthesizing',
          checkpoints: ['stems'],
          ...(tc.error ? { error: tc.error } : {}),
        };
        authStore.user = viewerUser;
        const rendered = render(DubbingJobModal, {
          props: { open: true, onClose: vi.fn() },
        });
        expect(rendered.body).toContain('jm-readonly-gate');
        expect(rendered.body).toContain(tc.expectedHeading);
        expect(rendered.body).toContain(tc.expectedClass);
        expect(rendered.body).toContain(tc.expectedRole);
        if (tc.error) expect(rendered.body).toContain(tc.error);
        expect(rendered.body).not.toContain('u455-c');
        expect(rendered.body).not.toContain('u454-resume-btn');
        expect(rendered.body).not.toContain('↻ Resume');
        expect(rendered.body).not.toContain('Hold to Cancel');
        expect(rendered.body).not.toContain('Hold to Delete');
      }
    } finally {
      authStore.user = null;
      dubbingStore.reset();
    }
  });

  it('keeps DubbingJobModal and DubbingCueReviewModal accessible in read-only mode for viewers', () => {
    const viewerUser: UserResponse = { id: 2, username: 'viewer', role: 'viewer' };

    // Layout mounts read-only DubbingJobModal for viewers and keeps DubbingCueReviewModal mounted outside !isViewer
    expect(layoutSrc).toContain('DubbingJobModal');
    expect(layoutSrc).toContain("dubbingStore.activeSurface === 'tracker'");
    expect(cueReviewSrc).toContain('authStore.isViewer');

    try {
      authStore.user = null;
      const operatorCueModal = render(DubbingCueReviewModal, {
        props: { open: true, jobId: 'job-cue-1', onClose: vi.fn() },
      });
      expect(operatorCueModal.body).toContain('Hot Remix');
      expect(operatorCueModal.body).toContain('Exceptions / UNKNOWN');
      expect(operatorCueModal.body).toContain('All Cues');

      authStore.user = viewerUser;
      const viewerCueModal = render(DubbingCueReviewModal, {
        props: { open: true, jobId: 'job-cue-1', onClose: vi.fn() },
      });
      expect(viewerCueModal.body).toContain('is-readonly');
      expect(viewerCueModal.body).toContain('Exceptions / UNKNOWN');
      expect(viewerCueModal.body).toContain('All Cues');
      expect(viewerCueModal.body).toContain('Refresh');
      expect(viewerCueModal.body).not.toContain('Hot Remix');
      expect(viewerCueModal.body).not.toContain('♪ Lock Song');
      expect(viewerCueModal.body).not.toContain('Save ($0)');
      expect(viewerCueModal.body).not.toContain('Save &amp; Re-synth');
    } finally {
      authStore.user = null;
    }
  });

  it('formats filenames, relative times, batch breakdowns, pagination summaries, and updated sorting accurately', () => {
    expect(formatSourceFileName('/data/media/tv/Show/S01E01.mkv')).toBe('S01E01.mkv');
    expect(formatSourceFileName('C:\\Media\\Movies\\Film.mkv')).toBe('Film.mkv');
    expect(formatSourceFileName('')).toBe('');
    expect(formatSourceFileName(null)).toBe('');

    const now = Date.parse('2026-12-25T12:00:00.000Z');
    expect(formatRelativeTime('2026-12-25T11:59:40.000Z', now)).toBe('Just now');
    expect(formatRelativeTime('2026-12-25T11:50:00.000Z', now)).toBe('10m ago');
    expect(formatRelativeTime('2026-12-25T09:00:00.000Z', now)).toBe('3h ago');
    expect(formatRelativeTime('2026-12-23T12:00:00.000Z', now)).toBe('2d ago');
    expect(formatRelativeTime('invalid-date', now)).toBe('—');
    expect(formatRelativeTime(null, now)).toBe('—');

    expect(
      formatBatchBreakdown({
        activeCount: 1,
        waitingCount: 1,
        pausedCount: 1,
        awaitingCount: 2,
        failedCount: 0,
        doneCount: 3,
        cancelledCount: 0,
      }),
    ).toEqual([
      { label: '1 running', tone: 'primary' },
      { label: '2 action', tone: 'warning' },
      { label: '1 waiting', tone: 'info' },
      { label: '1 paused', tone: 'warning' },
      { label: '3 done', tone: 'success' },
    ]);

    expect(formatDubbingPaginationSummary(1, 8, 0, 0)).toBe('Showing 0 jobs');
    expect(formatDubbingPaginationSummary(1, 8, 1, 1)).toBe('Showing 1–1 of 1 job');
    expect(formatDubbingPaginationSummary(2, 8, 12, 12)).toBe('Showing 9–12 of 12 jobs');
    expect(formatDubbingPaginationSummary(1, 8, 10, 18)).toBe('Showing 1–8 of 10 items (18 jobs)');

    const rows = buildDubbingQueueRows(
      [
        {
          id: 'b-old',
          title: 'Older',
          jobs: [{ id: 'j-old', label: 'Older', status: 'completed', updated_at: '2026-12-20T00:00:00Z' }],
        },
        {
          id: 'b-new',
          title: 'Newer',
          jobs: [{ id: 'j-new', label: 'Newer', status: 'completed', updated_at: '2026-12-25T10:00:00Z' }],
        },
      ],
      'all',
      '',
    ).rows;
    expect(sortDubbingQueueRows(rows, 'updated', 'desc').map((r) => r.key)).toEqual([
      'job:j-new',
      'job:j-old',
    ]);
  });

  it('renders V6.3.0 5-pool utilization pills, ResourceGovernor zone, throttled highlight, bulk toolbar, checkboxes, and job stepper', () => {
    const tel = render(DubbingTelemetryStrip, {
      props: {
        health: {
          status: 'ok',
          version: '6.3.0',
          gpu: { name: 'RTX 5060 Ti', memory_free_mb: 12000, memory_total_mb: 16311 },
          lanes: {
            pools: {
              probe_nfs: { name: 'probe_nfs', base_max_units: 2, dynamic_max_units: 2, reserved_units: 1, vip_waiters: 0, active_count: 1 },
              gpu_vram: { name: 'gpu_vram', base_max_units: 1, dynamic_max_units: 1, reserved_units: 1, vip_waiters: 0, active_count: 1 },
              cpu_dsp: { name: 'cpu_dsp', base_max_units: 3, dynamic_max_units: 2, reserved_units: 2, vip_waiters: 1, active_count: 1 },
              llm_net: { name: 'llm_net', base_max_units: 3, dynamic_max_units: 3, reserved_units: 1, vip_waiters: 0, active_count: 1 },
              tts_synth: { name: 'tts_synth', base_max_units: 3, dynamic_max_units: 3, reserved_units: 0, vip_waiters: 0, active_count: 0 },
              publish_io: { name: 'publish_io', base_max_units: 2, dynamic_max_units: 2, reserved_units: 0, vip_waiters: 0, active_count: 0 },
            },
            resource_governor: {
              zone: 'YELLOW',
              signals: {
                active_nonreclaimable_mb: 6144,
                file_cache_mb: 2048,
                cpu_some_avg10: 12.4,
                vram_free_mb: 12000,
                ssd_free_gb: 95.0,
              },
            },
            wip_ledger: {
              wip_jobs: 4,
              active_mix_jobs: 1,
              queued_by_status: { queued_gpu: 2, queued_tts: 1 },
            },
          },
        },
      },
    });
    expect(tel.body).toContain('PROBE_NFS');
    expect(tel.body).toContain('GPU_VRAM');
    expect(tel.body).toContain('CPU_DSP');
    expect(tel.body).toContain('LLM_NET');
    expect(tel.body).toContain('TTS_SYNTH');
    expect(tel.body).toContain('PUBLISH_IO');
    expect(tel.body).toContain('is-throttled');
    expect(tel.body).toContain('↓3');
    expect(tel.body).toContain('VIP 1');
    expect(tel.body).toContain('YELLOW');
    expect(tel.body).toContain('12.4%');
    expect(tel.body).toContain('WIP');

    const tbl = render(DubbingQueueTable, {
      props: baseProps(
        [
          {
            id: 'b-paused',
            title: 'Paused Series',
            scope: 'season',
            jobs: [
              { id: 'j-p1', label: 'S01E02', season_number: 1, episode_number: 2, status: 'held', progress: 0.4 },
              { id: 'j-p2', label: 'S01E01', season_number: 1, episode_number: 1, status: 'queued_gpu', progress: 0.1 },
            ],
          },
        ],
        {
          expandedBatches: new Set(['b-paused']),
          onPauseJob: vi.fn(),
          onResumeJob: vi.fn(),
          onPauseBatch: vi.fn(),
          onResumeBatch: vi.fn(),
          onBulkAction: vi.fn(),
        },
      ),
    });
    expect(tbl.body).toContain('Pause All');
    expect(tbl.body).toContain('Resume All');
    expect(tbl.body).toContain('Clean Completed');
    expect(tbl.body).toContain('aria-label="Select all visible jobs"');
    expect(tbl.body).toContain('aria-label="More actions for batch Paused Series"');
    expect(tbl.body).toContain('dq-ltree-branch');
    expect(tbl.body).toContain('Wait·GPU_VRAM');
    expect(tbl.body).toContain('PAUSED');
    // Natural episode ordering: S01E01 before S01E02
    expect(tbl.body.indexOf('S01E01')).toBeLessThan(tbl.body.indexOf('S01E02'));
    expect(queueTableSrc).toContain('LucianBulkDock');
    expect(queueTableSrc).toContain('DubbingContextMenu');
    expect(queueTableSrc).toContain('e.stopPropagation()');

    dubbingStore.reset();
    authStore.user = null;
    dubbingStore.activeBatchId = 'b-step';
    dubbingStore.activeBatch = {
      id: 'b-step',
      title: 'Step Batch',
      jobs: [
        { id: 'j-s1', label: 'Ep 1', status: 'held', progress: 0.2 },
        { id: 'j-s2', label: 'Ep 2', status: 'queued_tts', progress: 0.5 },
      ],
    };
    dubbingStore.selectedDetailJobId = 'j-s1';
    const modal = render(DubbingJobModal, { props: { open: true, onClose: vi.fn() } });
    expect(modal.body).toContain('Previous job (Arrow Up / K)');
    expect(modal.body).toContain('Next job (Arrow Down / J)');
    expect(modal.body).toContain('Job Paused');
    expect(modal.body).toContain('Resume Job');
    dubbingStore.reset();
  });
});
