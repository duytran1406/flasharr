<script lang="ts">
  import { untrack } from 'svelte';
  import {
    AlertTriangle,
    ArrowLeft,
    ChevronDown,
    ChevronUp,
    Copy,
    Download,
    ExternalLink,
    Pause,
    Play,
    RefreshCw,
    RotateCcw,
    Sparkles,
    Terminal,
    ThumbsUp,
    Volume2,
    X,
  } from 'lucide-svelte';
  import { Badge, Button, Modal } from '@media-set/core-ui';
  import { SvelteSet } from 'svelte/reactivity';
  import HoldToConfirmButton from '$lib/components/ui/HoldToConfirmButton.svelte';
  import LucianSelect from '$lib/components/ui/LucianSelect.svelte';
  import {
    approveDubbingBatch,
    approveDubbingTitleSubtitle,
    approveJob,
    cancelDubbingBatch,
    cancelJob,
    deleteJob,
    downloadJobArchivedViSrt,
    dubarrStudioUrl,
    exportSrtUrl,
    exportVttUrl,
    fetchDubbingBatch,
    fetchDubbingTitleSubtitles,
    formatDubbingApiError,
    getJobDetail,
    isTerminalDubbingStatus,
    pauseJob,
    reconcileDubbingJobTts,
    remixJob,
    resumeJob,
    retryDubbingJob,
    type DubbingJobDetail,
    type DubbingJobRecord,
    type DubbingResumeStep,
  } from '$lib/api/dubbing';
  import { authStore } from '$lib/stores/auth.svelte';
  import { dubbingStore } from '$lib/stores/dubbing.svelte';
  import { toasts } from '$lib/stores/toasts';
  import {
    buildFallbackVoiceOptions,
    buildMacroStageProgress,
    buildPipelineStepMetrics,
    buildPipelineSteps,
    buildRestartStepOptions,
    buildStageSubtasks,
    classifyJobStatusGroup,
    computeJobElapsedSeconds,
    extractV6TelemetryBadges,
    formatCheckpointLabel,
    formatCredits,
    formatDurationSec,
    formatIntroOutroBadge,
    formatLogTime,
    formatStageLabel,
    getJobActionFlags,
    groupActivityLogByStep,
    isApprovalCardStatus,
    isPausedStatus,
    isRecoveryCardStatus,
    jobIdOf,
    mergeJobActivityLog,
    parseCheckpoints,
    resolvePipelineStepIndex,
    resolveRecoveryPrimaryAction,
    resolveVoiceLoaderState,
    statusBadgeTone,
  } from './dubbingManagementHelpers';
  import { normalizeGateInfo } from './dubbingWizardHelpers';
  import DubbingDegradationsPills from './DubbingDegradationsPills.svelte';
  import LucianApprovalCard from './lucian/LucianApprovalCard.svelte';
  import LucianMacroProgressStrip from './lucian/LucianMacroProgressStrip.svelte';
  import LucianPipelineSteps, {
    type LucianPipelineStep,
  } from './lucian/LucianPipelineSteps.svelte';
  import LucianVoiceLoaderBanner from './lucian/LucianVoiceLoaderBanner.svelte';

  interface Props {
    open: boolean;
    onBackToWizard?: () => void;
    onClose: () => void;
  }

  let { open, onBackToWizard, onClose }: Props = $props();

  const uid = $props.id();

  let selectedJobIndex = $state(0);
  let lastSyncedJobId = $state<string | null>(null);
  let detailCache = $state<DubbingJobDetail | null>(null);
  let detailLoading = $state(false);
  let detailError = $state('');

  // Dual-mode action card state (#455)
  let gateActionBusy = $state(false);
  let gateActionState = $state<'ask' | 'run' | 'ok' | 'no'>('ask');
  let gateRemember = $state(false);
  let selectedFallbackVoiceId = $state('');
  let restartStep = $state<string>('auto');
  let actionBusy = $state(false);
  let busyKind = $state<'pause' | 'resume' | 'retry' | 'remix' | 'cancel' | 'delete' | null>(null);
  let refreshBusy = $state(false);
  let downloadingArchivedSrt = $state(false);
  let archivedSrtUnavailable = $state(false);
  let approvingSrt = $state(false);
  let approvedSrtForJobId = $state<string | null>(null);
  const readOnly = $derived(authStore.isViewer);

  // Unified inline tree expansion state (#454 + #453)
  let selectedStepId = $state<string | null>(null);
  let expandedStepIds = new SvelteSet<string>();
  let userToggledSteps = new SvelteSet<string>();
  let lastAutoStepId = '';
  let loadedJobId = '';
  let lastRestartInitJobId = '';

  // Live elapsed clock
  let nowMs = $state(Date.now());
  let lastHydratedStatusKey = '';

  const batch = $derived(dubbingStore.activeBatch);
  const batchId = $derived(dubbingStore.activeBatchId);
  const batchTitle = $derived(
    String(
      batch?.title ??
        dubbingStore.context?.title ??
        dubbingStore.selectedJobDetail?.title ??
        'Dubbing Job',
    ),
  );

  const jobs = $derived.by((): DubbingJobRecord[] => {
    const raw = Array.isArray(batch?.jobs) ? (batch.jobs as DubbingJobRecord[]) : [];
    if (raw.length > 0) return raw;
    if (dubbingStore.selectedJobDetail) return [dubbingStore.selectedJobDetail];
    return [];
  });

  $effect(() => {
    const targetId = dubbingStore.selectedDetailJobId;
    if (!targetId || jobs.length === 0) return;
    const current = jobs[selectedJobIndex];
    if (targetId === lastSyncedJobId && current && jobIdOf(current) === targetId) return;
    const idx = jobs.findIndex((j) => jobIdOf(j) === targetId);
    if (idx >= 0) {
      selectedJobIndex = idx;
      lastSyncedJobId = targetId;
    }
  });

  const safeSelectedIndex = $derived(
    jobs.length === 0 ? 0 : Math.min(Math.max(0, selectedJobIndex), jobs.length - 1),
  );
  const activeJob = $derived<DubbingJobRecord | null>(jobs[safeSelectedIndex] ?? null);
  const activeJobId = $derived(activeJob ? jobIdOf(activeJob) : '');
  const activeLive = $derived(activeJobId ? (dubbingStore.liveByJobId[activeJobId] ?? null) : null);

  const activeDetail = $derived.by((): DubbingJobDetail | null => {
    if (detailCache && jobIdOf(detailCache) === activeJobId) return detailCache;
    if (dubbingStore.selectedJobDetail && jobIdOf(dubbingStore.selectedJobDetail) === activeJobId) {
      return dubbingStore.selectedJobDetail;
    }
    return activeJob ? ({ ...activeJob } as DubbingJobDetail) : null;
  });

  const activeStatus = $derived(
    String(
      activeLive?.status ?? activeDetail?.status ?? activeJob?.status ?? batch?.status ?? 'queued',
    )
      .trim()
      .toLowerCase(),
  );
  const statusGroup = $derived(classifyJobStatusGroup(activeStatus));
  const isTerminal = $derived(isTerminalDubbingStatus(activeStatus));
  const showApprovalCard = $derived(isApprovalCardStatus(activeStatus));
  const showPausedCard = $derived(isPausedStatus(activeStatus));
  const showRecoveryCard = $derived(isRecoveryCardStatus(activeStatus));

  const queueJobIds = $derived.by((): string[] => {
    if (jobs.length > 1) {
      return jobs.map((j) => jobIdOf(j)).filter(Boolean);
    }
    const ids: string[] = [];
    for (const b of dubbingStore.batches) {
      const bj = Array.isArray(b.jobs) ? b.jobs : [];
      for (const j of bj) {
        const id = jobIdOf(j);
        if (id) ids.push(id);
      }
    }
    return ids;
  });
  const stepperIndex = $derived(activeJobId ? queueJobIds.indexOf(activeJobId) : -1);
  const canStepPrev = $derived(stepperIndex > 0);
  const canStepNext = $derived(stepperIndex >= 0 && stepperIndex < queueJobIds.length - 1);

  const activeProgress = $derived.by((): number | null => {
    const p = activeLive?.progress ?? activeDetail?.progress ?? activeJob?.progress;
    if (typeof p === 'number' && Number.isFinite(p)) {
      return p > 1
        ? Math.min(100, Math.max(0, Math.round(p)))
        : Math.min(100, Math.max(0, Math.round(p * 100)));
    }
    return statusGroup === 'completed' ? 100 : null;
  });

  const activeError = $derived(
    activeLive?.error ??
      (typeof activeDetail?.error === 'string' && activeDetail.error.trim()
        ? activeDetail.error.trim()
        : null),
  );

  const activityLines = $derived(
    mergeJobActivityLog({
      stageLog: activeDetail?.stage_log,
      liveLog: activeJobId ? dubbingStore.activityLogByJobId[activeJobId] : null,
      currentStage: activeStatus,
      currentMessage:
        activeLive?.message ??
        (typeof activeDetail?.stage_message === 'string' ? activeDetail.stage_message : null),
      currentProgress: activeProgress,
      currentError: activeError,
      currentTs: activeDetail?.updated_at ?? null,
    }),
  );

  const checkpoints = $derived(
    parseCheckpoints(activeDetail?.checkpoints ?? activeJob?.checkpoints),
  );

  const checkpointPills = $derived(
    checkpoints.map((key) => ({ key, label: formatCheckpointLabel(key) })),
  );

  const archivedViSrtPath = $derived.by(() => {
    const raw = (activeDetail as Record<string, unknown> | null)?.artifacts as
      Record<string, unknown> | undefined;
    const p = raw?.archived_vi_srt;
    return typeof p === 'string' && p.trim() ? p.trim() : null;
  });

  const jobScopeKey = $derived.by(() => {
    const d = activeDetail as Record<string, unknown> | null;
    const raw =
      (typeof d?.scope_key === 'string' && d.scope_key.trim()) ||
      (typeof d?.scope_ref === 'string' && d.scope_ref.trim()) ||
      (typeof batch?.scope_ref === 'string' && batch.scope_ref.trim()) ||
      '';
    return raw || null;
  });

  async function handleDownloadArchivedViSrt() {
    if (!activeJobId || downloadingArchivedSrt) return;
    downloadingArchivedSrt = true;
    try {
      await downloadJobArchivedViSrt(activeJobId);
      archivedSrtUnavailable = false;
      toasts.success(`Downloaded ${activeJobId}.vi.srt`);
    } catch (err) {
      if (err instanceof Error && err.message.includes('not available')) {
        archivedSrtUnavailable = true;
      }
      toasts.error(
        formatDubbingApiError(err, 'Archived VI SRT is not available yet for this job.'),
      );
    } finally {
      downloadingArchivedSrt = false;
    }
  }

  async function handleApproveSrtForBible() {
    if (!activeJobId || !jobScopeKey || approvingSrt || readOnly) return;
    approvingSrt = true;
    try {
      const res = await fetchDubbingTitleSubtitles(jobScopeKey, { lang: 'vi' });
      const match = (res.subtitles ?? []).find(
        (item) =>
          item.job_id === activeJobId ||
          (archivedViSrtPath && item.file_path === archivedViSrtPath),
      );
      if (!match) {
        toasts.info('No archived VI subtitle entry was found for this job yet.');
        return;
      }
      await approveDubbingTitleSubtitle(jobScopeKey, match.id, {
        approved: true,
        evolve_now: false,
      });
      approvedSrtForJobId = activeJobId;
      toasts.success('Approved VI SRT for Series Bible.');
    } catch (err) {
      toasts.error(formatDubbingApiError(err, 'Failed to approve SRT for Series Bible.'));
    } finally {
      approvingSrt = false;
    }
  }

  const pipelineSteps = $derived(
    buildPipelineSteps({
      status: activeStatus,
      stage: activeDetail?.stage,
      phase: activeDetail?.phase,
      error: activeError,
      checkpoints,
      failed_at_step: activeDetail?.failed_at_step ?? activeJob?.failed_at_step ?? null,
      stage_log: activeDetail?.stage_log,
    }),
  );

  const currentStepIndex = $derived(
    resolvePipelineStepIndex({
      status: activeStatus,
      stage: activeDetail?.stage,
      phase: activeDetail?.phase,
      failed_at_step: activeDetail?.failed_at_step ?? activeJob?.failed_at_step ?? null,
      stage_log: activeDetail?.stage_log,
    }),
  );

  const macroProgress = $derived(
    buildMacroStageProgress(
      {
        status: activeStatus,
        stage: activeDetail?.stage,
        phase: activeDetail?.phase,
        failed_at_step: activeDetail?.failed_at_step ?? activeJob?.failed_at_step ?? null,
        stage_log: activeDetail?.stage_log,
      },
      pipelineSteps,
      activeProgress,
    ),
  );

  const macroMode = $derived<'run' | 'done' | 'warn' | 'fail'>(
    macroProgress.isDone
      ? 'done'
      : activeStatus === 'failed' || activeStatus === 'cancelled' || activeStatus === 'skipped'
        ? 'fail'
        : showApprovalCard || showRecoveryCard
          ? 'warn'
          : 'run',
  );

  const creditsValue = $derived(
    activeDetail?.actual_credits ??
      activeDetail?.stage_summary?.qc_report?.credits?.credits ??
      activeDetail?.credits ??
      activeJob?.actual_credits ??
      activeJob?.credits ??
      null,
  );

  const stepLogGroups = $derived(groupActivityLogByStep(activityLines, pipelineSteps));

  const mergedJobForMetrics = $derived<Partial<DubbingJobDetail> | null>(
    activeDetail
      ? {
          ...activeDetail,
          status: activeStatus,
          progress: activeProgress != null ? activeProgress / 100 : activeDetail.progress,
          actual_credits: creditsValue,
        }
      : activeJob
        ? {
            ...activeJob,
            status: activeStatus,
            progress: activeProgress != null ? activeProgress / 100 : activeJob.progress,
            actual_credits: creditsValue,
          }
        : null,
  );

  const stepMetrics = $derived(buildPipelineStepMetrics(mergedJobForMetrics, currentStepIndex));

  const lucianTreeSteps = $derived.by((): LucianPipelineStep[] =>
    pipelineSteps.map((step, idx) => {
      const group = stepLogGroups[idx];
      const uiState =
        step.state === 'done'
          ? 'done'
          : step.state === 'active'
            ? 'run'
            : step.state === 'waiting'
              ? 'warn'
              : step.state === 'error'
                ? 'fail'
                : 'wait';
      return {
        id: step.id,
        label: step.label,
        status:
          step.state === 'done'
            ? 'done'
            : step.state === 'active'
              ? 'run'
              : step.state === 'waiting'
                ? 'held'
                : step.state === 'error'
                  ? 'error'
                  : 'wait',
        cached: step.cached,
        summary: group?.shortSummary ?? '',
        metric: stepMetrics[idx] ?? '',
        subtasks: buildStageSubtasks(idx, mergedJobForMetrics, uiState),
        logs: group?.lines ?? [],
        expanded: expandedStepIds.has(step.id),
        isActiveRunning: !isTerminal && step.state === 'active',
        resumeStep: step.resumeStep,
        canInlineResume: !readOnly && step.canInlineResume,
        selected: selectedStepId === step.id,
      };
    }),
  );

  const voiceLoaderMode = $derived(resolveVoiceLoaderState(activeStatus));

  const hybridFallbackBadge = $derived(
    activeDetail?.hybrid_auto_fallback?.applied && activeDetail.hybrid_auto_fallback.badge
      ? activeDetail.hybrid_auto_fallback.badge
      : null,
  );

  const heartbeatLabel = $derived.by(() => {
    const ts = dubbingStore.lastEventAt;
    if (!ts) return isTerminal ? 'Synced' : 'SSE live';
    const timeStr = formatLogTime(new Date(ts).toISOString());
    return isTerminal ? `Updated ${timeStr}` : `SSE ${timeStr}`;
  });

  const elapsedLabel = $derived(
    formatDurationSec(
      computeJobElapsedSeconds(
        {
          status: activeStatus,
          elapsed_seconds: activeDetail?.elapsed_seconds ?? activeJob?.elapsed_seconds,
          started_at: activeDetail?.started_at ?? activeJob?.started_at,
          created_at: activeDetail?.created_at ?? activeJob?.created_at,
          completed_at: activeDetail?.completed_at ?? activeJob?.completed_at,
          updated_at: activeDetail?.updated_at ?? activeJob?.updated_at,
        },
        nowMs,
      ),
    ),
  );

  const normalizedGate = $derived(
    normalizeGateInfo(
      (activeJobId ? dubbingStore.gateInfoByJobId[activeJobId] : null) ??
        activeDetail?.gate_info ??
        activeLive?.payload?.gate_info,
      activeStatus,
    ),
  );

  const approvalDetailText = $derived.by(() => {
    const items: string[] = [];
    const seen = new Set<string>();
    for (const raw of [
      ...(activeDetail?.recheck_hard_blockers ?? []),
      ...(activeDetail?.recheck_reasons ?? []),
    ]) {
      if (typeof raw !== 'string') continue;
      const trimmed = raw.trim();
      if (!trimmed || seen.has(trimmed)) continue;
      seen.add(trimmed);
      items.push(trimmed);
    }
    return items.join(' · ');
  });

  const readOnlyGate = $derived.by(() => {
    const stepLabel = macroProgress.failedStepLabel ?? formatStageLabel(activeStatus);
    const isGpuWait = activeStatus === 'needs_gpu';
    const isCancelled = activeStatus === 'cancelled';
    const tone: 'warning' | 'danger' | 'info' | 'neutral' = showApprovalCard
      ? 'warning'
      : isGpuWait
        ? 'info'
        : isCancelled
          ? 'neutral'
          : 'danger';
    const defaultTitle =
      activeStatus === 'awaiting_approval'
        ? 'Awaiting Approval'
        : showApprovalCard
          ? `Awaiting approval: ${formatStageLabel(activeStatus)}`
          : isGpuWait
            ? 'Waiting for GPU'
            : isCancelled
              ? 'Job Cancelled'
              : `Recovery required: ${formatStageLabel(activeStatus)}`;
    const defaultSubtitle = showApprovalCard
      ? 'Waiting for an operator to approve speaker fallback options before TTS synthesis begins.'
      : isGpuWait
        ? 'Waiting for a GPU worker to become available.'
        : isCancelled
          ? `Job was cancelled at ${stepLabel}.`
          : `Job stopped at ${stepLabel}. Operator recovery required.`;

    return {
      tone,
      isAlert: tone === 'danger',
      title: normalizedGate?.title ?? defaultTitle,
      subtitle: normalizedGate?.cause || defaultSubtitle,
    };
  });

  const fallbackVoiceOptions = $derived(
    buildFallbackVoiceOptions(activeDetail).map((opt) => ({
      value: opt.voiceId,
      label: opt.recommended ? `${opt.name} (Recommended)` : opt.name,
      sub: opt.gender ?? undefined,
    })),
  );

  const recoveryAction = $derived(
    resolveRecoveryPrimaryAction({
      status: activeStatus,
      resumable_from_step:
        activeDetail?.resumable_from_step ?? activeJob?.resumable_from_step ?? null,
      failed_at_step: activeDetail?.failed_at_step ?? activeJob?.failed_at_step ?? null,
    }),
  );

  const actionFlags = $derived(
    getJobActionFlags({
      status: activeStatus,
      error: activeError,
      unknown_count: activeDetail?.unknown_count,
      review_item_count: activeDetail?.review_item_count,
    }),
  );

  const episodeSwitcherOptions = $derived(
    jobs.map((ep, idx) => ({
      value: String(idx),
      label: `${ep.label || ep.title || `Item ${idx + 1}`} — ${formatStageLabel(ep.status)}`,
    })),
  );

  const qcReport = $derived(activeDetail?.stage_summary?.qc_report ?? null);
  const timingReport = $derived(
    activeDetail?.stage_summary?.timing_report ?? qcReport?.timing ?? null,
  );
  const characterMatcher = $derived.by(() => {
    const cm = activeDetail?.stage_summary?.character_matcher;
    return cm && typeof cm === 'object' ? (cm as Record<string, unknown>) : null;
  });
  const durationLabel = $derived.by(() => {
    const rawMs = activeDetail?.duration_ms ?? activeJob?.duration_ms;
    if (typeof rawMs === 'number' && Number.isFinite(rawMs) && rawMs > 0) {
      return formatDurationSec(rawMs / 1000);
    }
    const rawSec =
      activeDetail?.duration_seconds ??
      activeDetail?.duration_sec ??
      activeJob?.duration_seconds ??
      activeJob?.duration_sec;
    if (typeof rawSec === 'number' && Number.isFinite(rawSec) && rawSec > 0) {
      return formatDurationSec(rawSec);
    }
    return elapsedLabel;
  });
  const speakerMatcherSummary = $derived.by(() => {
    if (
      characterMatcher &&
      typeof characterMatcher.encoder_used === 'string' &&
      characterMatcher.encoder_used
    ) {
      const resolved =
        typeof characterMatcher.resolved_total === 'number' ? characterMatcher.resolved_total : 0;
      return `${characterMatcher.encoder_used} (+${resolved})`;
    }
    if (timingReport?.start_deviation_ms?.p95 != null) {
      return `p95 ${Math.round(timingReport.start_deviation_ms.p95)} ms`;
    }
    return '—';
  });
  const introOutroBadge = $derived(
    formatIntroOutroBadge(
      activeDetail?.intro_outro ??
        activeDetail?.stage_summary?.intro_outro ??
        activeJob?.intro_outro,
    ),
  );
  const v6TelemetryBadges = $derived(extractV6TelemetryBadges(activeDetail?.stage_summary));
  const sourcePath = $derived(
    activeDetail?.source_path ??
      activeDetail?.canonical_path ??
      activeJob?.source_path ??
      activeJob?.canonical_path ??
      '—',
  );
  const outputVideo = $derived(
    activeDetail?.output_video ?? activeDetail?.stage_summary?.output_video ?? null,
  );
  const outputMka = $derived(
    activeDetail?.output_mka ?? activeDetail?.stage_summary?.output_mka ?? null,
  );

  const restartOptions = $derived(
    buildRestartStepOptions(
      activeDetail?.resumable_from_step ?? activeJob?.resumable_from_step ?? null,
    ),
  );

  // Tick elapsed clock while modal is open and job is active
  $effect(() => {
    if (!open || isTerminal || typeof window === 'undefined') return;
    const id = window.setInterval(() => {
      nowMs = Date.now();
    }, 1000);
    return () => window.clearInterval(id);
  });

  // Sync default fallback voice & restart step when job detail changes
  $effect(() => {
    if (fallbackVoiceOptions.length > 0 && !selectedFallbackVoiceId) {
      selectedFallbackVoiceId = fallbackVoiceOptions[0].value;
    }
  });

  $effect(() => {
    const jobId = activeJobId;
    if (!jobId || jobId === lastRestartInitJobId) return;
    const suggested = activeDetail?.resumable_from_step ?? activeJob?.resumable_from_step;
    if (suggested && restartOptions.some((o) => o.value === suggested)) {
      restartStep = suggested;
      lastRestartInitJobId = jobId;
    } else if (recoveryAction.fromStep) {
      restartStep = recoveryAction.fromStep;
      lastRestartInitJobId = jobId;
    } else {
      restartStep = 'auto';
      lastRestartInitJobId = jobId;
    }
  });

  // Smart auto-expand: open active/failed step and collapse previous auto-expanded step,
  // while respecting every manual user toggle in userToggledSteps.
  $effect(() => {
    const focusStep =
      pipelineSteps.find((s) => s.state === 'error' || s.state === 'waiting') ??
      pipelineSteps.find((s) => s.state === 'active') ??
      pipelineSteps[currentStepIndex] ??
      pipelineSteps[pipelineSteps.length - 1];
    if (!focusStep) return;
    const curStepId = focusStep.id;
    if (curStepId === lastAutoStepId) return;
    if (lastAutoStepId && !userToggledSteps.has(lastAutoStepId)) {
      expandedStepIds.delete(lastAutoStepId);
    }
    if (!userToggledSteps.has(curStepId)) {
      expandedStepIds.add(curStepId);
    }
    lastAutoStepId = curStepId;
    selectedStepId = curStepId;
  });

  // Quietly mirror store detail updates for the open job without resetting accordion/gate UI.
  $effect(() => {
    const detail = dubbingStore.selectedJobDetail;
    const jobId = activeJobId;
    if (!open || !jobId || !detail) return;
    if (jobIdOf(detail) === jobId) {
      detailCache = detail;
    }
  });

  // Reset card state and load full detail ONLY when opening modal or switching to a different jobId.
  $effect(() => {
    const isOpen = open;
    const jobId = activeJobId;
    if (!isOpen || !jobId) {
      loadedJobId = '';
      lastRestartInitJobId = '';
      return;
    }
    if (jobId === loadedJobId) return;
    loadedJobId = jobId;

    gateActionState = 'ask';
    gateActionBusy = false;
    gateRemember = false;
    selectedFallbackVoiceId = '';
    expandedStepIds.clear();
    userToggledSteps.clear();
    lastAutoStepId = '';

    const preloaded = untrack(() =>
      dubbingStore.selectedJobDetail && jobIdOf(dubbingStore.selectedJobDetail) === jobId
        ? dubbingStore.selectedJobDetail
        : null,
    );
    if (preloaded && Array.isArray(preloaded.stage_log)) {
      detailCache = preloaded;
      detailLoading = false;
      detailError = '';
      return;
    }

    let cancelled = false;
    detailLoading = untrack(() => !activeDetail);
    detailError = '';
    void getJobDetail(jobId)
      .then((detail) => {
        if (cancelled) return;
        detailCache = detail;
        dubbingStore.selectedJobDetail = detail;
      })
      .catch((err) => {
        if (cancelled) return;
        detailError = formatDubbingApiError(err, 'Could not load job details.');
      })
      .finally(() => {
        if (!cancelled) detailLoading = false;
      });
    return () => {
      cancelled = true;
    };
  });

  // Hydrate full detail when WS transitions into a terminal or gated state
  $effect(() => {
    if (!open || !activeJobId) return;
    if (!isTerminal && !showApprovalCard && !showRecoveryCard) return;
    const statusKey = `${activeJobId}:${activeStatus}`;
    if (statusKey === lastHydratedStatusKey) return;
    lastHydratedStatusKey = statusKey;
    void getJobDetail(activeJobId)
      .then((detail) => {
        if (jobIdOf(detail) === activeJobId) {
          detailCache = detail;
          dubbingStore.selectedJobDetail = detail;
        }
      })
      .catch(() => {
        /* Keep last known detail on transient failure. */
      });
  });

  function handleToggleStep(stepId: string, nextOpen: boolean) {
    userToggledSteps.add(stepId);
    if (nextOpen) {
      expandedStepIds.add(stepId);
    } else {
      expandedStepIds.delete(stepId);
    }
  }

  function handleSelectStep(stepId: string) {
    selectedStepId = stepId;
    userToggledSteps.add(stepId);
    expandedStepIds.add(stepId);
  }

  async function copyActivityLog() {
    if (activityLines.length === 0) return;
    const text = activityLines
      .map((line) => {
        const pct = line.progressPct != null ? ` (${line.progressPct}%)` : '';
        return `[${line.timeLabel}] [${line.stageLabel}]${pct} ${line.message}`;
      })
      .join('\n');
    try {
      await navigator.clipboard.writeText(text);
      toasts.success('Copied activity log to clipboard.');
    } catch {
      toasts.error('Could not copy activity log.');
    }
  }

  function selectEpisode(index: number) {
    if (index < 0 || index >= jobs.length) return;
    selectedJobIndex = index;
    const jId = jobIdOf(jobs[index]);
    if (jId) {
      lastSyncedJobId = jId;
      dubbingStore.selectedDetailJobId = jId;
    }
  }

  function stepJob(delta: -1 | 1) {
    if (jobs.length > 1) {
      const nextIdx = safeSelectedIndex + delta;
      if (nextIdx >= 0 && nextIdx < jobs.length) {
        selectEpisode(nextIdx);
      }
      return;
    }
    if (stepperIndex < 0) return;
    const nextId = queueJobIds[stepperIndex + delta];
    if (nextId) {
      void dubbingStore.openJobInspector(nextId);
    }
  }

  function handleKeydown(event: KeyboardEvent) {
    if (queueJobIds.length <= 1) return;
    const target = event.target as HTMLElement | null;
    if (target) {
      const tag = target.tagName.toLowerCase();
      if (
        tag === 'input' ||
        tag === 'textarea' ||
        tag === 'select' ||
        tag === 'button' ||
        target.isContentEditable
      ) {
        return;
      }
    }
    if (event.key === 'ArrowDown' || event.key === 'j' || event.key === 'J') {
      event.preventDefault();
      stepJob(1);
    } else if (event.key === 'ArrowUp' || event.key === 'k' || event.key === 'K') {
      event.preventDefault();
      stepJob(-1);
    }
  }

  async function handlePause() {
    if (readOnly || !activeJobId) return;
    actionBusy = true;
    busyKind = 'pause';
    try {
      await pauseJob(activeJobId);
      toasts.info('Paused dubbing job.');
      await refreshAll();
      void dubbingStore.refreshBatches(50);
    } catch (err) {
      toasts.error(formatDubbingApiError(err, 'Could not pause this job.'));
    } finally {
      actionBusy = false;
      busyKind = null;
    }
  }

  async function handleResume() {
    if (readOnly || !activeJobId) return;
    actionBusy = true;
    busyKind = 'resume';
    try {
      await resumeJob(activeJobId);
      toasts.success('Resumed dubbing job.');
      await refreshAll();
      void dubbingStore.refreshBatches(50);
    } catch (err) {
      toasts.error(formatDubbingApiError(err, 'Could not resume this job.'));
    } finally {
      actionBusy = false;
      busyKind = null;
    }
  }

  async function refreshAll() {
    refreshBusy = true;
    try {
      await Promise.allSettled([
        batchId ? dubbingStore.refreshActiveBatch() : Promise.resolve(null),
        activeJobId
          ? getJobDetail(activeJobId).then((d) => {
              detailCache = d;
              dubbingStore.selectedJobDetail = d;
            })
          : Promise.resolve(null),
      ]);
    } finally {
      refreshBusy = false;
    }
  }

  async function handleApprove(
    strategy: 'recommended_fallback' | 'keep_original',
    applyToBatch = false,
  ) {
    if (readOnly || (!activeJobId && !batchId)) return;
    gateActionBusy = true;
    gateActionState = 'run';
    const voiceId =
      strategy === 'recommended_fallback' && selectedFallbackVoiceId.trim()
        ? selectedFallbackVoiceId.trim()
        : undefined;
    try {
      if ((applyToBatch || gateRemember) && batchId && jobs.length > 1) {
        const res = await approveDubbingBatch(batchId, {
          strategy,
          ...(voiceId ? { fallback_voice_id: voiceId } : {}),
          acknowledge_recheck: true,
        });
        const count = Array.isArray(res.approved_job_ids) ? res.approved_job_ids.length : 0;
        toasts.success(
          count > 0
            ? `Approved ${count} queued job${count === 1 ? '' : 's'} with selected decision.`
            : 'Approved batch decision.',
        );
      } else if (activeJobId) {
        await approveJob(activeJobId, {
          strategy,
          ...(voiceId ? { fallback_voice_id: voiceId } : {}),
          acknowledge_recheck: true,
        });
        toasts.success(
          strategy === 'keep_original'
            ? 'Approved job — keeping original audio for unmatched lines.'
            : 'Approved job with recommended fallback voice.',
        );
      }
      gateActionState = 'ok';
      await refreshAll();
      void dubbingStore.refreshBatches(50);
    } catch (err) {
      gateActionState = 'ask';
      toasts.error(formatDubbingApiError(err, 'Could not approve this job.'));
    } finally {
      gateActionBusy = false;
    }
  }

  async function handleResumeFromStep(step: string) {
    if (readOnly || !activeJobId) return;
    gateActionBusy = true;
    actionBusy = true;
    busyKind = 'retry';
    gateActionState = 'run';
    const normalizedStep = (step || 'auto').trim() as DubbingResumeStep;
    try {
      await retryDubbingJob(activeJobId, { from_step: normalizedStep });
      toasts.success(`Resuming job from ${normalizedStep}.`);
      gateActionState = 'ok';
      await refreshAll();
      void dubbingStore.refreshBatches(50);
    } catch (err) {
      gateActionState = 'ask';
      toasts.error(formatDubbingApiError(err, 'Could not resume this job.'));
    } finally {
      gateActionBusy = false;
      actionBusy = false;
      busyKind = null;
    }
  }

  async function handleRetryWithAsr() {
    if (readOnly || !activeJobId) return;
    gateActionBusy = true;
    actionBusy = true;
    busyKind = 'retry';
    gateActionState = 'run';
    try {
      await retryDubbingJob(activeJobId, { from_step: 'transcribing', enable_asr: true });
      toasts.success('Retrying job with Whisper ASR.');
      gateActionState = 'ok';
      await refreshAll();
      void dubbingStore.refreshBatches(50);
    } catch (err) {
      gateActionState = 'ask';
      toasts.error(formatDubbingApiError(err, 'Could not retry with Whisper ASR.'));
    } finally {
      gateActionBusy = false;
      actionBusy = false;
      busyKind = null;
    }
  }

  async function handleReconcileTts() {
    if (readOnly || !activeJobId) return;
    gateActionBusy = true;
    actionBusy = true;
    busyKind = 'retry';
    gateActionState = 'run';
    try {
      await reconcileDubbingJobTts(activeJobId, { resume: true, clear_provider_hold: true });
      toasts.success('Reconciled TTS cache and resumed synthesis.');
      gateActionState = 'ok';
      await refreshAll();
      void dubbingStore.refreshBatches(50);
    } catch (err) {
      gateActionState = 'ask';
      toasts.error(formatDubbingApiError(err, 'Could not reconcile TTS holds.'));
    } finally {
      gateActionBusy = false;
      actionBusy = false;
      busyKind = null;
    }
  }

  async function handleRetryPublish() {
    if (readOnly || !activeJobId) return;
    gateActionBusy = true;
    actionBusy = true;
    busyKind = 'retry';
    gateActionState = 'run';
    try {
      await retryDubbingJob(activeJobId, { from_step: 'publishing' });
      toasts.success('Retrying publish ($0 credit).');
      gateActionState = 'ok';
      await refreshAll();
      void dubbingStore.refreshBatches(50);
    } catch (err) {
      gateActionState = 'ask';
      toasts.error(formatDubbingApiError(err, 'Could not retry publish.'));
    } finally {
      gateActionBusy = false;
      actionBusy = false;
      busyKind = null;
    }
  }

  async function handlePrimaryRecovery() {
    if (readOnly) return;
    switch (recoveryAction.kind) {
      case 'retry_asr':
        return handleRetryWithAsr();
      case 'reconcile_tts':
        return handleReconcileTts();
      case 'retry_publish':
        return handleRetryPublish();
      case 'resume_step':
        return handleResumeFromStep(recoveryAction.fromStep ?? 'auto');
    }
  }

  async function handleCancel() {
    if (readOnly || isTerminal) return;
    actionBusy = true;
    busyKind = 'cancel';
    try {
      if (jobs.length > 1 && batchId) {
        await cancelDubbingBatch(batchId);
        toasts.info(`Cancelled batch ${batchTitle}.`);
      } else if (activeJobId) {
        await cancelJob(activeJobId);
        toasts.info('Cancelled dubbing job.');
      }
      await refreshAll();
      void dubbingStore.refreshBatches(50);
    } catch (err) {
      toasts.error(formatDubbingApiError(err, 'Could not cancel this job.'));
    } finally {
      actionBusy = false;
      busyKind = null;
    }
  }

  async function handleRemix() {
    if (readOnly || !activeJobId) return;
    actionBusy = true;
    busyKind = 'remix';
    try {
      await remixJob(activeJobId, {});
      toasts.success('Triggered Hot Remix & republish.');
      await refreshAll();
      void dubbingStore.refreshBatches(50);
    } catch (err) {
      toasts.error(formatDubbingApiError(err, 'Could not trigger Hot Remix.'));
    } finally {
      actionBusy = false;
      busyKind = null;
    }
  }

  async function handleDelete() {
    if (readOnly || !activeJobId) return;
    actionBusy = true;
    busyKind = 'delete';
    try {
      await deleteJob(activeJobId);
      toasts.success('Deleted dubbing job.');
      await dubbingStore.refreshBatches(50);
      if (batchId && jobs.length > 1) {
        await fetchDubbingBatch(batchId)
          .then((b) => (dubbingStore.activeBatch = b))
          .catch(() => onClose());
      } else {
        onClose();
      }
    } catch (err) {
      toasts.error(formatDubbingApiError(err, 'Could not delete this job.'));
    } finally {
      actionBusy = false;
      busyKind = null;
    }
  }
</script>

<Modal
  {open}
  {onClose}
  size="xl"
  surface="flat"
  noPad
  accent="var(--cui-primary)"
  ariaLabel="Dubbing Job Inspector"
>
  {#snippet header()}
    <div class="jm-header">
      <div class="jm-header-left">
        {#if onBackToWizard && !readOnly}
          <Button variant="ghost" size="sm" onclick={onBackToWizard}>
            <ArrowLeft size={14} aria-hidden="true" />
            Wizard
          </Button>
        {/if}
        <div class="jm-title-block">
          <div class="jm-title-row">
            <h2 class="jm-title">{batchTitle}</h2>
            <Badge tone={statusBadgeTone(activeStatus)} size="xs" mono>
              {formatStageLabel(activeStatus)}
            </Badge>
            {#if activeProgress != null && !isTerminal}
              <span class="jm-pct mono">{activeProgress}%</span>
            {/if}
          </div>
          {#if activeJob?.label && activeJob.label !== batchTitle}
            <p class="jm-subtitle">{activeJob.label}</p>
          {/if}
        </div>
      </div>

      <div class="jm-header-actions">
        {#if queueJobIds.length > 1}
          <div class="jm-stepper" role="group" aria-label="Step between jobs">
            <button
              type="button"
              class="jm-step-btn"
              disabled={!canStepPrev}
              aria-label="Previous job (Arrow Up / K)"
              title="Previous job (↑ / K)"
              onclick={() => stepJob(-1)}
            >
              <ChevronUp size={14} aria-hidden="true" />
            </button>
            <span class="jm-step-pos mono">{stepperIndex + 1}/{queueJobIds.length}</span>
            <button
              type="button"
              class="jm-step-btn"
              disabled={!canStepNext}
              aria-label="Next job (Arrow Down / J)"
              title="Next job (↓ / J)"
              onclick={() => stepJob(1)}
            >
              <ChevronDown size={14} aria-hidden="true" />
            </button>
          </div>
        {/if}
        <Button variant="ghost" size="sm" loading={refreshBusy} onclick={refreshAll}>
          <RefreshCw size={14} aria-hidden="true" />
          Refresh
        </Button>
        {#if activeStatus === 'needs_studio_review'}
          {@const studioHref = dubarrStudioUrl(dubbingStore.dubbingPublicUrl, activeJobId)}
          {#if studioHref}
            <a class="jm-studio-link" href={studioHref} target="_blank" rel="noopener noreferrer">
              <ExternalLink size={13} aria-hidden="true" />
              Open in Dubarr Studio
            </a>
          {/if}
        {/if}
        <button type="button" class="cui-icon-button" aria-label="Close" onclick={onClose}>
          <X size={18} aria-hidden="true" />
        </button>
      </div>
    </div>
  {/snippet}

  <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
  <div
    class="jm-shell"
    role="region"
    aria-label="Job status and controls"
    onkeydown={handleKeydown}
  >
    {#if jobs.length > 1}
      <div class="jm-ep-switcher">
        <span class="jm-ep-label">Episode ({safeSelectedIndex + 1}/{jobs.length})</span>
        <div class="jm-ep-select">
          <LucianSelect
            id="{uid}-ep-select"
            ariaLabel="Select episode"
            options={episodeSwitcherOptions}
            value={String(safeSelectedIndex)}
            onchange={(v) => selectEpisode(Number.parseInt(v, 10))}
          />
        </div>
      </div>
    {/if}

    {#if detailLoading && !activeDetail}
      <div class="jm-empty">Loading job details…</div>
    {:else if detailError && !activeDetail}
      <div class="jm-alert is-danger" role="alert">
        <AlertTriangle size={15} aria-hidden="true" />
        <span>{detailError}</span>
      </div>
    {:else}
      <!-- #087 Top Full-Width Macro Progress Strip (flex: none) -->
      <LucianMacroProgressStrip
        stages={macroProgress.macroStages}
        activeIndex={macroProgress.activeMacroIndex}
        progressPct={macroProgress.progressPct}
        {elapsedLabel}
        creditsLabel={formatCredits(creditsValue)}
        failedStepLabel={macroProgress.failedStepLabel}
        isDone={macroProgress.isDone}
        isMoving={macroProgress.isMoving}
        mode={macroMode}
        headline={activeLive?.message ??
          activeDetail?.stage_message ??
          formatStageLabel(activeStatus)}
      />

      <!-- 2-Pane Split: Unified #454 + #453 Tree (left ~60%) + Sticky Inspector (right ~40%) -->
      <div class="jd-split-tree">
        <!-- Left Wide Pane: Unified Expandable Pipeline & Live-Log Tree -->
        <section class="jd-pane-tree" aria-label="Pipeline Steps and Live Logs">
          <div class="jm-section-head jm-tree-head">
            <span class="jm-log-title">
              <Terminal size={13} aria-hidden="true" />
              <span class="jm-kicker">Live Activity Log</span>
              {#if !isTerminal}
                <span class="jm-live-pill">LIVE</span>
              {/if}
              <Badge tone="neutral" size="xs" mono>{activityLines.length} events</Badge>
            </span>

            <div class="jm-log-actions">
              <Button
                variant="ghost"
                size="sm"
                disabled={activityLines.length === 0}
                onclick={copyActivityLog}
              >
                <Copy size={12} aria-hidden="true" />
                Copy
              </Button>
            </div>
          </div>

          <div role="log" aria-live="polite" aria-relevant="additions">
            <LucianPipelineSteps
              treeMode
              steps={lucianTreeSteps}
              ariaLabel="Pipeline task steps"
              footerWorkingText={macroProgress.failedStepLabel
                ? `Stopped at ${macroProgress.failedStepLabel}`
                : formatStageLabel(activeStatus)}
              footerDoneText="Published"
              footerMeta={elapsedLabel !== '—' ? `· ${elapsedLabel}` : ''}
              busy={actionBusy || gateActionBusy}
              onSelectStep={handleSelectStep}
              onToggleStep={handleToggleStep}
              onResumeStep={readOnly ? undefined : (step) => void handleResumeFromStep(step)}
              onRefresh={() => void refreshAll()}
            />
          </div>
        </section>

        <!-- Right Sticky Pane: #084 Voice Loader + #455 Action Card + 2x2 KPI + Metadata -->
        <aside class="jd-pane-side" aria-label="Live Engine and Job Summary">
          <LucianVoiceLoaderBanner
            mode={voiceLoaderMode}
            statusLabel={formatStageLabel(activeStatus)}
            statusTone={statusBadgeTone(activeStatus)}
            message={activeLive?.message ?? activeDetail?.stage_message ?? null}
            {hybridFallbackBadge}
            {heartbeatLabel}
            isLive={!isTerminal}
          />

          {#if !readOnly && showApprovalCard}
            <LucianApprovalCard
              mode="approval"
              title={normalizedGate?.title ?? `Action required: ${formatStageLabel(activeStatus)}`}
              subtitle={normalizedGate?.cause ||
                'Review speaker fallback options before TTS synthesis begins.'}
              detail={approvalDetailText}
              status={gateActionState}
              busy={gateActionBusy}
              allowLabel={gateRemember && jobs.length > 1
                ? 'Approve Batch (Fallback)'
                : 'Approve with Recommended Fallback'}
              denyLabel="Keep Original for UNKNOWN"
              reviewLabel={activeJobId && actionFlags.hasReviewExceptions
                ? `Review Exceptions (${actionFlags.reviewExceptionCount})`
                : activeJobId
                  ? 'Review Cues (A/B)'
                  : undefined}
              rememberLabel={jobs.length > 1 && batchId
                ? 'Apply to all queued episodes'
                : undefined}
              bind:remember={gateRemember}
              voiceOptions={fallbackVoiceOptions}
              bind:selectedVoiceId={selectedFallbackVoiceId}
              onallow={(rememberBatch) => void handleApprove('recommended_fallback', rememberBatch)}
              ondeny={() => void handleApprove('keep_original', false)}
              onreview={activeJobId ? () => dubbingStore.openCueReview(activeJobId) : undefined}
            />
          {:else if showPausedCard}
            <div class="jm-readonly-gate is-info" role="status">
              <div class="jm-readonly-gate-head">
                <Pause size={14} aria-hidden="true" />
                <strong>Job Paused</strong>
              </div>
              <p class="jm-readonly-gate-sub">
                Cooperatively held without discarding checkpoints or TTS cache. Resume whenever you
                are ready.
              </p>
              {#if !readOnly && activeJobId}
                <div class="jm-paused-actions">
                  <Button
                    variant="primary"
                    size="sm"
                    disabled={actionBusy}
                    loading={busyKind === 'resume'}
                    onclick={() => void handleResume()}
                  >
                    <Play size={13} aria-hidden="true" />
                    Resume Job
                  </Button>
                </div>
              {/if}
            </div>
          {:else if !readOnly && showRecoveryCard}
            <LucianApprovalCard
              mode="recovery"
              title={normalizedGate?.title ??
                `Recovery required: ${formatStageLabel(activeStatus)}`}
              subtitle={normalizedGate?.cause ||
                `Job stopped at ${macroProgress.failedStepLabel ?? formatStageLabel(activeStatus)}.`}
              detail={activeError ?? ''}
              status={gateActionState}
              busy={gateActionBusy || actionBusy}
              {checkpointPills}
              {restartOptions}
              bind:restartStep
              primaryRecoveryLabel={recoveryAction.label}
              primaryRecoveryHint={recoveryAction.hint}
              onPrimaryRecovery={() => void handlePrimaryRecovery()}
              onResumeSelected={(step) => void handleResumeFromStep(step)}
            />
          {:else if readOnly && (showApprovalCard || showRecoveryCard)}
            <div
              class="jm-readonly-gate"
              class:is-recovery={readOnlyGate.tone === 'danger'}
              class:is-info={readOnlyGate.tone === 'info'}
              class:is-neutral={readOnlyGate.tone === 'neutral'}
              role={readOnlyGate.isAlert ? 'alert' : 'status'}
            >
              <div class="jm-readonly-gate-head">
                <AlertTriangle size={14} aria-hidden="true" />
                <strong>{readOnlyGate.title}</strong>
              </div>
              <p class="jm-readonly-gate-sub">{readOnlyGate.subtitle}</p>
              {#if showApprovalCard && approvalDetailText}
                <p class="jm-readonly-gate-detail mono">{approvalDetailText}</p>
              {/if}
              {#if showRecoveryCard && activeError}
                <p class="jm-readonly-gate-detail mono">{activeError}</p>
              {/if}
              {#if showRecoveryCard && checkpointPills.length > 0}
                <div class="jm-readonly-ckps" aria-label="Preserved checkpoints">
                  <span class="jm-readonly-ckps-label">Kept checkpoints:</span>
                  {#each checkpointPills as ckp (ckp.key)}
                    <span class="jm-readonly-ckp-pill">{ckp.label} ✓</span>
                  {/each}
                </div>
              {/if}
            </div>
          {/if}

          {#if activeError && !showRecoveryCard}
            <div class="jm-error-box" role="alert">
              <AlertTriangle size={14} aria-hidden="true" />
              <span>{activeError}</span>
            </div>
          {/if}

          {#if activeDetail?.degradations?.length}
            <DubbingDegradationsPills degradations={activeDetail.degradations} />
          {/if}

          {#if qcReport?.warnings?.length}
            <div class="jm-warnings-box">
              <strong>QC Warnings:</strong>
              <ul class="jm-warning-list">
                {#each qcReport.warnings as warning (warning)}
                  <li>{warning}</li>
                {/each}
              </ul>
            </div>
          {/if}

          <!-- Always-visible 2x2 KPI Stats Grid -->
          <div class="jd-stats-grid" aria-label="Job metrics">
            <div class="jm-stat">
              <span class="jm-stat-label">Cues / UNKNOWN</span>
              <span class="jm-stat-val mono">
                {qcReport?.total_cues ?? activeDetail?.cue_count ?? 0} / {qcReport?.unknown_count ??
                  activeDetail?.unknown_count ??
                  0}
              </span>
            </div>
            <div class="jm-stat">
              <span class="jm-stat-label">Credits Used</span>
              <span class="jm-stat-val mono">{formatCredits(creditsValue)}</span>
            </div>
            <div class="jm-stat">
              <span class="jm-stat-label">Duration</span>
              <span class="jm-stat-val mono">{durationLabel}</span>
            </div>
            <div class="jm-stat">
              <span class="jm-stat-label">Speaker Matcher</span>
              <span class="jm-stat-val mono">{speakerMatcherSummary}</span>
            </div>
            {#if introOutroBadge}
              <div class="jm-stat jm-stat-span">
                <span class="jm-stat-label">Intro / Outro</span>
                <span class="jm-stat-val">{introOutroBadge}</span>
              </div>
            {/if}
          </div>

          <!-- Job Metadata & Output Paths -->
          <div class="jm-meta-block">
            <div class="jm-path-row">
              <span class="jm-path-label">Source</span>
              <code class="jm-path-val">{sourcePath}</code>
            </div>
            {#if outputVideo}
              <div class="jm-path-row">
                <span class="jm-path-label">Output Video</span>
                <code class="jm-path-val">{outputVideo}</code>
              </div>
            {/if}
            {#if outputMka}
              <div class="jm-path-row">
                <span class="jm-path-label">Output Audio</span>
                <code class="jm-path-val">{outputMka}</code>
              </div>
            {/if}

            {#if v6TelemetryBadges.length > 0}
              <div class="jm-v6-row">
                {#each v6TelemetryBadges as badge (badge)}
                  <span class="jm-v6-pill">{badge}</span>
                {/each}
              </div>
            {/if}

            {#if activeJobId && (isTerminal || outputVideo || outputMka || archivedViSrtPath || (activeDetail?.cue_count ?? 0) > 0)}
              <div class="jm-gate0-strip" data-testid="job-gate0-strip">
                <Sparkles size={13} aria-hidden="true" />
                <span>
                  <strong>Gate 0:</strong> Subtitle Discovery &amp; Bible Evolution
                  {#if archivedViSrtPath}
                    · Archived VI SRT ✓
                  {/if}
                </span>
              </div>
              <div class="jm-export-links">
                <Button
                  variant="primary"
                  size="sm"
                  loading={downloadingArchivedSrt}
                  disabled={archivedSrtUnavailable}
                  title={archivedSrtUnavailable
                    ? 'Archived VI SRT not available on Dubarr (404)'
                    : 'Download mandatory archived .vi.srt from Dubarr'}
                  onclick={() => void handleDownloadArchivedViSrt()}
                >
                  <Download size={13} aria-hidden="true" />
                  Download VI SRT
                </Button>
                {#if !readOnly && jobScopeKey}
                  <Button
                    variant={approvedSrtForJobId === activeJobId ? 'primary' : 'secondary'}
                    size="sm"
                    loading={approvingSrt}
                    onclick={() => void handleApproveSrtForBible()}
                  >
                    <ThumbsUp size={13} aria-hidden="true" />
                    {approvedSrtForJobId === activeJobId ? 'Approved ✓' : 'Approve SRT for Bible'}
                  </Button>
                {/if}
                <!-- eslint-disable svelte/no-navigation-without-resolve -->
                <a
                  class="cui-button"
                  data-variant="ghost"
                  href={exportVttUrl(activeJobId)}
                  download
                >
                  <Download size={13} aria-hidden="true" />
                  Download .vtt
                </a>
                <a
                  class="cui-button"
                  data-variant="ghost"
                  href={exportSrtUrl(activeJobId)}
                  download
                >
                  <Download size={13} aria-hidden="true" />
                  Download .srt
                </a>
                <!-- eslint-enable svelte/no-navigation-without-resolve -->
                {#if !readOnly}
                  <Button
                    variant="secondary"
                    size="sm"
                    disabled={actionBusy}
                    loading={busyKind === 'remix'}
                    onclick={handleRemix}
                  >
                    <RefreshCw size={13} aria-hidden="true" />
                    Hot Remix
                  </Button>
                {/if}
              </div>
            {/if}
          </div>
        </aside>
      </div>
    {/if}
  </div>

  {#snippet footer()}
    <div class="jm-footer">
      <div class="jm-footer-left">
        {#if actionFlags.canReviewCues && activeJobId}
          <Button
            variant="secondary"
            size="sm"
            onclick={() => dubbingStore.openCueReview(activeJobId)}
          >
            <Volume2 size={14} aria-hidden="true" />
            Review Cues (A/B)
          </Button>
        {/if}
        {#if !readOnly && actionFlags.canResume && activeJobId}
          <Button
            variant="primary"
            size="sm"
            disabled={actionBusy}
            loading={busyKind === 'resume'}
            onclick={() => void handleResume()}
          >
            <Play size={14} aria-hidden="true" />
            Resume
          </Button>
        {:else if !readOnly && actionFlags.canPause && activeJobId}
          <Button
            variant="secondary"
            size="sm"
            disabled={actionBusy}
            loading={busyKind === 'pause'}
            onclick={() => void handlePause()}
          >
            <Pause size={14} aria-hidden="true" />
            Pause
          </Button>
        {/if}
        {#if !readOnly && actionFlags.canRetry && !showRecoveryCard}
          <Button
            variant="secondary"
            size="sm"
            disabled={actionBusy}
            loading={busyKind === 'retry'}
            onclick={() => void handleResumeFromStep('auto')}
          >
            <RotateCcw size={14} aria-hidden="true" />
            Retry
          </Button>
        {/if}
      </div>

      <div class="jm-footer-right">
        {#if !readOnly && !isTerminal && actionFlags.canCancel}
          <HoldToConfirmButton
            label={jobs.length > 1 && batchId ? 'Hold to Cancel Batch' : 'Hold to Cancel'}
            loadingLabel="Cancelling…"
            icon="cancel"
            tone="warning"
            size="sm"
            holdMs={1100}
            disabled={actionBusy}
            loading={busyKind === 'cancel'}
            onConfirm={handleCancel}
          />
        {/if}
        {#if !readOnly && actionFlags.canDelete && activeJobId}
          <HoldToConfirmButton
            label="Hold to Delete"
            loadingLabel="Deleting…"
            icon="delete"
            tone="danger"
            size="sm"
            holdMs={1100}
            disabled={actionBusy}
            loading={busyKind === 'delete'}
            onConfirm={handleDelete}
          />
        {/if}
        <Button variant="secondary" size="sm" onclick={onClose}>Close</Button>
      </div>
    </div>
  {/snippet}
</Modal>

<style>
  .jm-header {
    width: 100%;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--cui-space-md);
    padding: 0.85rem 1.2rem;
    border-bottom: 1px solid var(--cui-line);
    background: var(--cui-surface-1);
  }
  .jm-header-left,
  .jm-header-actions {
    display: flex;
    align-items: center;
    gap: var(--cui-space-sm);
    min-width: 0;
  }
  .jm-stepper {
    display: inline-flex;
    align-items: center;
    gap: 2px;
    padding: 2px;
    border: 1px solid var(--cui-line);
    clip-path: var(--cui-chamfer-xs);
    background: var(--cui-surface-2);
  }
  .jm-step-btn {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 24px;
    height: 24px;
    padding: 0;
    border: 0;
    background: transparent;
    color: var(--cui-text-secondary);
    cursor: pointer;
  }
  .jm-step-btn:hover:not(:disabled) {
    color: var(--cui-primary);
    background: var(--cui-surface-3);
  }
  .jm-step-btn:disabled {
    opacity: 0.35;
    cursor: default;
  }
  .jm-step-pos {
    padding: 0 4px;
    font-size: 11px;
    color: var(--cui-text-secondary);
  }
  .jm-paused-actions {
    margin-top: 8px;
  }
  .jm-title-block {
    min-width: 0;
  }
  .jm-title-row {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    flex-wrap: wrap;
  }
  .jm-title {
    margin: 0;
    font: 700 var(--cui-text-lg) / 1.25 var(--cui-font-heading);
    color: var(--cui-text-primary);
  }
  .jm-subtitle {
    margin: 0.15rem 0 0;
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
  }
  .jm-pct {
    font-size: var(--cui-text-xs);
    color: var(--cui-primary);
    font-weight: 700;
  }
  .jm-shell {
    display: flex;
    flex-direction: column;
    min-height: min(74dvh, 700px);
    overscroll-behavior: contain;
  }
  .jm-ep-switcher {
    display: flex;
    align-items: center;
    gap: var(--cui-space-sm);
    padding: 0.55rem 1rem;
    border-bottom: 1px solid var(--cui-line);
    background: var(--cui-surface-1);
  }
  .jm-ep-label {
    font-size: var(--cui-text-xs);
    font-weight: 600;
    color: var(--cui-text-secondary);
    white-space: nowrap;
  }
  :global(dialog:modal),
  :global(dialog::backdrop) {
    overscroll-behavior: contain;
  }
  .jm-ep-select {
    flex: 1;
    max-width: 380px;
    min-width: 0;
  }
  .jd-split-tree {
    flex: none;
    display: grid;
    grid-template-columns: minmax(0, 1.35fr) minmax(340px, 0.95fr);
    gap: 16px;
    align-items: start;
    padding: 14px 16px 16px;
  }
  .jd-pane-tree {
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .jd-pane-side {
    position: sticky;
    top: 0;
    display: flex;
    flex-direction: column;
    gap: 12px;
    min-width: 0;
  }
  .jm-tree-head {
    padding: 0 2px;
  }
  .jm-empty {
    padding: 2rem;
    text-align: center;
    color: var(--cui-text-secondary);
    font-size: var(--cui-text-sm);
  }
  .jm-section-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--cui-space-sm);
    flex-wrap: wrap;
  }
  .jm-kicker {
    font-size: 0.7rem;
    font-weight: 700;
    letter-spacing: 0.06em;
    text-transform: uppercase;
    color: var(--cui-text-secondary);
  }
  .jm-alert {
    display: flex;
    align-items: flex-start;
    gap: 0.5rem;
    padding: 0.7rem 0.85rem;
    border: 1px solid var(--cui-line);
    font-size: var(--cui-text-xs);
  }
  .jm-alert.is-danger {
    border-color: color-mix(in srgb, var(--cui-danger) 50%, var(--cui-line));
    background: color-mix(in srgb, var(--cui-danger) 8%, var(--cui-surface-1));
    color: var(--cui-danger);
  }
  .jm-error-box {
    display: flex;
    align-items: flex-start;
    gap: 8px;
    padding: 11px 14px;
    border-radius: 12px;
    background: color-mix(in srgb, var(--cui-danger) 10%, transparent);
    border: 1px solid color-mix(in srgb, var(--cui-danger) 35%, transparent);
    color: var(--cui-danger);
    font-family: var(--cui-font-mono);
    font-size: 12px;
    white-space: pre-wrap;
    word-break: break-word;
  }
  .jm-warnings-box {
    padding: 10px 14px;
    border-radius: 12px;
    background: color-mix(in srgb, var(--cui-warning) 10%, transparent);
    border: 1px solid color-mix(in srgb, var(--cui-warning) 30%, transparent);
    color: var(--cui-warning);
    font-size: 12px;
  }
  .jm-readonly-gate {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 12px 14px;
    background: color-mix(in srgb, var(--cui-warning) 8%, var(--cui-surface-1));
    border: 1px solid color-mix(in srgb, var(--cui-warning) 40%, var(--cui-line));
    color: var(--cui-text-primary);
  }
  .jm-readonly-gate.is-recovery {
    background: color-mix(in srgb, var(--cui-danger) 8%, var(--cui-surface-1));
    border-color: color-mix(in srgb, var(--cui-danger) 42%, var(--cui-line));
  }
  .jm-readonly-gate.is-info {
    background: color-mix(in srgb, var(--cui-info, var(--cui-primary)) 8%, var(--cui-surface-1));
    border-color: color-mix(in srgb, var(--cui-info, var(--cui-primary)) 40%, var(--cui-line));
  }
  .jm-readonly-gate.is-neutral {
    background: var(--cui-surface-1);
    border-color: var(--cui-line-strong, var(--cui-line));
  }
  .jm-readonly-gate-head {
    display: flex;
    align-items: center;
    gap: 7px;
    font-size: 13px;
    color: var(--cui-warning);
  }
  .jm-readonly-gate.is-recovery .jm-readonly-gate-head {
    color: var(--cui-danger);
  }
  .jm-readonly-gate.is-info .jm-readonly-gate-head {
    color: var(--cui-info, var(--cui-primary));
  }
  .jm-readonly-gate.is-neutral .jm-readonly-gate-head {
    color: var(--cui-text-secondary);
  }
  .jm-readonly-gate-sub {
    margin: 0;
    font-size: 12px;
    color: var(--cui-text-secondary);
  }
  .jm-readonly-gate-detail {
    margin: 2px 0 0;
    padding-top: 6px;
    border-top: 1px solid var(--cui-line);
    font-size: 11.5px;
    color: var(--cui-text-primary);
    white-space: pre-wrap;
    word-break: break-word;
  }
  .jm-readonly-ckps {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
    padding-top: 4px;
  }
  .jm-readonly-ckps-label {
    font-size: 11px;
    font-weight: 700;
    color: var(--cui-text-secondary);
  }
  .jm-readonly-ckp-pill {
    display: inline-flex;
    align-items: center;
    height: 20px;
    padding: 0 7px;
    border: 1px solid color-mix(in srgb, var(--cui-success) 42%, transparent);
    background: color-mix(in srgb, var(--cui-success) 12%, transparent);
    color: var(--cui-success);
    font-size: 10.5px;
    font-weight: 700;
  }
  .jm-log-title {
    display: inline-flex;
    align-items: center;
    gap: 0.45rem;
    color: var(--cui-primary);
  }
  .jm-live-pill {
    font-size: 0.62rem;
    font-weight: 700;
    letter-spacing: 0.08em;
    padding: 0.1rem 0.35rem;
    border: 1px solid color-mix(in srgb, var(--cui-primary) 55%, transparent);
    background: color-mix(in srgb, var(--cui-primary) 14%, transparent);
    color: var(--cui-primary);
    animation: jm-pulse 1.8s ease-in-out infinite;
  }
  @keyframes jm-pulse {
    0%,
    100% {
      opacity: 1;
    }
    50% {
      opacity: 0.45;
    }
  }
  .jm-log-actions {
    display: inline-flex;
    align-items: center;
    gap: 0.3rem;
  }
  .jd-stats-grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 10px;
  }
  .jm-stat {
    border: 1px solid var(--cui-line);
    background: var(--cui-surface-1);
    padding: 10px 12px;
    display: flex;
    flex-direction: column;
    gap: 0.15rem;
  }
  .jm-stat-span {
    grid-column: 1 / -1;
  }
  .jm-stat-label {
    font-size: 10.5px;
    font-weight: 650;
    letter-spacing: 0.05em;
    text-transform: uppercase;
    color: var(--cui-text-secondary);
  }
  .jm-stat-val {
    font-size: 15px;
    font-weight: 600;
    color: var(--cui-text-primary);
  }
  .jm-warning-list {
    margin: 6px 0 0;
    padding-left: 18px;
    font-size: 12px;
    color: var(--cui-warning);
  }
  .jm-meta-block {
    padding: 11px 14px;
    border: 1px solid var(--cui-line);
    background: var(--cui-surface-1);
    font-size: 12px;
    display: grid;
    gap: 6px;
    overflow-wrap: break-word;
  }
  .jm-path-row {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  .jm-path-label {
    font-size: 10px;
    font-weight: 700;
    letter-spacing: 0.06em;
    text-transform: uppercase;
    color: var(--cui-text-secondary);
  }
  .jm-path-val {
    word-break: break-all;
    font-size: 11.5px;
    font-family: var(--cui-font-mono);
    color: var(--cui-text-primary);
  }
  .jm-v6-row {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    margin-top: 4px;
  }
  .jm-v6-pill {
    font-size: 10.5px;
    font-weight: 600;
    padding: 2px 7px;
    border-radius: 999px;
    background: var(--cui-surface-2, var(--cui-surface-0));
    border: 1px solid var(--cui-line);
    color: var(--cui-text-secondary);
    white-space: nowrap;
  }
  .jm-export-links {
    display: flex;
    flex-wrap: wrap;
    gap: var(--cui-space-xs);
    padding-top: 6px;
    border-top: 1px solid var(--cui-line);
  }
  .jm-footer {
    width: 100%;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--cui-space-sm);
    padding: 0.8rem 1.2rem;
    border-top: 1px solid var(--cui-line);
    background: var(--cui-surface-1);
  }
  .jm-footer-left,
  .jm-footer-right {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--cui-space-xs);
  }
  .mono {
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
  }
  .jm-studio-link {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 0 10px;
    height: 30px;
    border-radius: var(--cui-radius-md);
    border: 1px solid var(--cui-warning);
    background: color-mix(in srgb, var(--cui-warning) 14%, transparent);
    color: var(--cui-warning);
    font-size: var(--cui-text-xs);
    font-weight: 600;
    text-decoration: none;
    white-space: nowrap;
  }
  .jm-studio-link:hover {
    background: color-mix(in srgb, var(--cui-warning) 22%, transparent);
  }
  @media (max-width: 900px) {
    .jm-shell {
      min-height: 0;
    }
    .jd-split-tree {
      grid-template-columns: 1fr;
    }
    .jd-pane-side {
      position: static;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .jm-live-pill {
      animation: none !important;
    }
  }
</style>
