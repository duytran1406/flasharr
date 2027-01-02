<script lang="ts">
  import {
    AudioLines,
    AudioWaveform,
    ExternalLink,
    Pause,
    Play,
    RefreshCw,
    RotateCcw,
    Settings2,
    SlidersHorizontal,
    Sparkles,
    Trash2,
    XCircle,
  } from 'lucide-svelte';
  import { afterNavigate } from '$app/navigation';
  import { page } from '$app/stores';
  import { onMount } from 'svelte';
  import { SvelteMap, SvelteSet } from 'svelte/reactivity';
  import { Badge, Button } from '@media-set/core-ui';
  import {
    approveDubbingBatch,
    approveJob,
    bulkQueueAction,
    cancelDubbingBatch,
    cancelJob,
    deleteBatch,
    deleteJob,
    fetchDubbingSettings,
    formatDubbingApiError,
    pauseDubbingBatch,
    pauseJob,
    reconcileDubbingJobTts,
    resumeDubbingBatch,
    resumeJob,
    retryDubbingJob,
    type DubbingApprovePayload,
    type DubbingBulkQueueAction,
    type DubbingConfigDto,
    type RetryDubbingJobRequest,
  } from '$lib/api/dubbing';
  import {
    buildDubbingQueueRows,
    buildPhaseChunks,
    formatBatchApproveToast,
    formatStageLabel,
    statusBadgeTone,
  } from '$lib/components/dubbing/dubbingManagementHelpers';
  import DubbingCueStudio from '$lib/components/dubbing/DubbingCueStudio.svelte';
  import DubbingDegradationsPills from '$lib/components/dubbing/DubbingDegradationsPills.svelte';
  import DubbingNavRail, {
    type DubbingNavSection,
  } from '$lib/components/dubbing/DubbingNavRail.svelte';
  import DubbingQueueTable from '$lib/components/dubbing/DubbingQueueTable.svelte';
  import DubbingRuntimeSettingsModal from '$lib/components/dubbing/DubbingRuntimeSettingsModal.svelte';
  import DubbingStickyTelemetryBar from '$lib/components/dubbing/DubbingStickyTelemetryBar.svelte';
  import DubbingTelemetryStrip from '$lib/components/dubbing/DubbingTelemetryStrip.svelte';
  import DubbingVoicesBiblePanel from '$lib/components/dubbing/DubbingVoicesBiblePanel.svelte';
  import { LucianDetailDrawer, type LucianDetailItem } from '$lib/components/dubbing/lucian';
  import DubbingSettingsCard from '$lib/components/settings/DubbingSettingsCard.svelte';
  import { capabilities } from '$lib/stores/capabilities.svelte';
  import { authStore } from '$lib/stores/auth.svelte';
  import { dubbingStore } from '$lib/stores/dubbing.svelte';
  import { pageHeader } from '$lib/stores/pageHeader.svelte';
  import { ensureRealtimeStatusSync, isRealtimeConnected } from '$lib/stores/system';
  import { toasts } from '$lib/stores/toasts';
  import { loadMediaPosterIndex, type MediaPosterIndex } from '$lib/utils/mediaPosterLookup';

  let loading = $state(true);
  let refreshing = $state(false);
  let showConnectionCard = $state(false);
  let config = $state<DubbingConfigDto | null>(null);
  let posterIndex = $state<MediaPosterIndex | null>(null);

  // Wave 3 P2 layout state
  let activeSection = $state<DubbingNavSection>('queue');
  let drawerOpen = $state(false);
  let drawerJobId = $state<string | null>(null);
  let cueStudioJobId = $state<string | null>(null);
  let deepLinkScope = $state<string | null>(null);
  let deepLinkTitle = $state<string | null>(null);
  let deepLinkFrom = $state<string | null>(null);

  function applyDubbingUrlParams(params: URLSearchParams) {
    const section = params.get('section')?.trim().toLowerCase();
    const scope = params.get('scope')?.trim();
    const title = params.get('title')?.trim();
    const from = params.get('from')?.trim();
    if (section === 'voices' || scope) {
      activeSection = 'voices';
    } else if (
      section === 'queue' ||
      section === 'cue-studio' ||
      section === 'telemetry' ||
      section === 'settings'
    ) {
      activeSection = section;
    }
    if (scope) deepLinkScope = scope;
    if (title) deepLinkTitle = title;
    if (from && from.startsWith('/') && !from.startsWith('//')) deepLinkFrom = from;
    else if (!from) deepLinkFrom = null;
  }

  type BusyActionKind =
    'approve' | 'pause' | 'resume' | 'retry' | 'reconcile' | 'cancel' | 'delete';
  let busyIds = new SvelteSet<string>();
  let busyActions = new SvelteMap<string, BusyActionKind>();
  let bulkBusy = $state(false);
  let handledQueryJob = '';

  let viewerMode = $derived(authStore.isViewer);
  let viewerEnabled = $state(false);
  const configured = $derived(
    viewerMode ? viewerEnabled : Boolean(config?.enabled && config?.api_key_set),
  );

  const connectionState = $derived.by(() => {
    if (!configured || dubbingStore.healthError) {
      return { label: 'Offline', tone: 'danger' as const };
    }
    if ($isRealtimeConnected) {
      return { label: 'Live', tone: 'success' as const };
    }
    return { label: 'Reconnecting', tone: 'warning' as const };
  });

  const liveSseState = $derived.by<'connected' | 'disconnected' | 'reconnecting' | 'unknown'>(
    () => {
      if (!configured || dubbingStore.healthError) return 'disconnected';
      if (dubbingStore.connectionState !== 'unknown') return dubbingStore.connectionState;
      return $isRealtimeConnected ? 'connected' : 'reconnecting';
    },
  );

  const lastSyncedLabel = $derived.by(() => {
    const ts = dubbingStore.lastSyncedAt;
    if (!ts) return null;
    return new Date(ts).toLocaleTimeString('en-US', {
      hour12: false,
      hour: '2-digit',
      minute: '2-digit',
      second: '2-digit',
    });
  });

  const queueView = $derived(
    buildDubbingQueueRows(dubbingStore.batches, 'all', '', dubbingStore.liveByJobId),
  );
  const queueCounts = $derived(queueView.counts);

  const allNormalizedJobs = $derived.by(() => {
    const list = [];
    for (const row of queueView.rows) {
      if (row.kind === 'single') list.push(row.job);
      else list.push(...row.jobs);
    }
    return list;
  });

  const drawerItems = $derived<LucianDetailItem[]>(
    allNormalizedJobs.map((j) => ({
      id: j.jobId,
      title: j.label,
      subtitle: j.sourcePath || formatStageLabel(j.status),
      badge: formatStageLabel(j.status),
      avatarText: (j.label || 'EP').slice(0, 2).toUpperCase(),
    })),
  );

  const seriesRosterSummary = $derived.by(() => {
    const map = new Map<string, { title: string; count: number; done: number; speakers: number }>();
    for (const b of dubbingStore.batches) {
      const title = (typeof b.title === 'string' && b.title.trim()) || 'Untitled';
      const existing = map.get(title) ?? { title, count: 0, done: 0, speakers: 0 };
      const jobs = Array.isArray(b.jobs) ? b.jobs : [];
      existing.count += jobs.length;
      for (const j of jobs) {
        if (!j || typeof j !== 'object') continue;
        const jr = j as Record<string, unknown>;
        const st = typeof jr.status === 'string' ? jr.status.toLowerCase() : '';
        if (st === 'completed' || st === 'published' || st === 'partial') existing.done += 1;
        const sp = typeof jr.speaker_count === 'number' ? jr.speaker_count : 0;
        if (sp > existing.speakers) existing.speakers = sp;
      }
      map.set(title, existing);
    }
    return [...map.values()].slice(0, 24);
  });

  function openEpisodeDrawer(jobId: string) {
    drawerJobId = jobId;
    drawerOpen = true;
    void dubbingStore.openJobInspector(jobId);
  }

  function openInCueStudio(jobId: string) {
    cueStudioJobId = jobId;
    drawerOpen = false;
    activeSection = 'cue-studio';
  }

  async function syncNow() {
    refreshing = true;
    try {
      await Promise.allSettled([dubbingStore.refreshHealth(), dubbingStore.refreshBatches(50)]);
      if (dubbingStore.selectedDetailJobId) {
        await dubbingStore.refreshSelectedJobDetail();
      }
    } finally {
      refreshing = false;
    }
  }

  async function loadAll(initial = false) {
    if (initial) loading = true;
    else refreshing = true;
    try {
      if (authStore.isViewer) {
        await capabilities.load();
        viewerEnabled = capabilities.has('dubbing');
        if (!viewerEnabled) {
          dubbingStore.health = null;
          dubbingStore.batches = [];
        } else {
          await Promise.allSettled([dubbingStore.refreshHealth(), dubbingStore.refreshBatches(50)]);
          if (dubbingStore.selectedDetailJobId) {
            await dubbingStore.refreshSelectedJobDetail();
          }
          const queryJob = $page.url.searchParams.get('job')?.trim();
          if (queryJob && queryJob !== handledQueryJob) {
            handledQueryJob = queryJob;
            openEpisodeDrawer(queryJob);
          }
        }
        return;
      }
      const cfg = await fetchDubbingSettings();
      config = cfg;
      if (!cfg.enabled || !cfg.api_key_set) {
        showConnectionCard = true;
        dubbingStore.health = null;
        dubbingStore.batches = [];
      } else {
        await Promise.allSettled([
          dubbingStore.refreshHealth(),
          dubbingStore.refreshBatches(50),
          capabilities.load(),
        ]);
        if (dubbingStore.selectedDetailJobId) {
          await dubbingStore.refreshSelectedJobDetail();
        }
        const queryJob = $page.url.searchParams.get('job')?.trim();
        if (queryJob && queryJob !== handledQueryJob) {
          handledQueryJob = queryJob;
          openEpisodeDrawer(queryJob);
        }
      }
    } catch (err) {
      dubbingStore.healthError = formatDubbingApiError(err, 'Unable to load Dubarr status.');
      showConnectionCard = true;
    } finally {
      loading = false;
      refreshing = false;
    }
  }

  async function runAction(
    id: string,
    kind: BusyActionKind,
    task: () => Promise<unknown>,
    successMsg: string,
  ) {
    if (!id || busyIds.has(id)) return;
    busyIds.add(id);
    busyActions.set(id, kind);
    try {
      await task();
      toasts.success(successMsg);
      await Promise.allSettled([dubbingStore.refreshBatches(50), dubbingStore.refreshHealth()]);
      if (dubbingStore.selectedDetailJobId === id) {
        await dubbingStore.refreshSelectedJobDetail();
      }
    } catch (err) {
      toasts.error(formatDubbingApiError(err));
    } finally {
      busyIds.delete(id);
      busyActions.delete(id);
    }
  }

  function handleApproveJob(jobId: string, payload?: DubbingApprovePayload) {
    const req: DubbingApprovePayload = payload ?? {
      strategy: 'recommended_fallback',
      acknowledge_recheck: true,
    };
    const label = req.strategy === 'keep_original' ? 'Keep Original' : 'Recommended Fallback';
    void runAction(
      jobId,
      'approve',
      () => approveJob(jobId, req),
      `Job ${jobId} approved (${label}).`,
    );
  }

  function handleApproveBatch(batchId: string, payload?: DubbingApprovePayload) {
    if (!batchId || busyIds.has(batchId)) return;
    const req: DubbingApprovePayload = payload ?? {
      strategy: 'recommended_fallback',
      acknowledge_recheck: true,
    };
    const label = req.strategy === 'keep_original' ? 'Keep Original' : 'Recommended Fallback';
    busyIds.add(batchId);
    busyActions.set(batchId, 'approve');
    void (async () => {
      try {
        const res = await approveDubbingBatch(batchId, req);
        toasts.success(formatBatchApproveToast(res, label));
        await Promise.allSettled([dubbingStore.refreshBatches(50), dubbingStore.refreshHealth()]);
        if (dubbingStore.selectedDetailJobId) {
          await dubbingStore.refreshSelectedJobDetail();
        }
      } catch (err) {
        toasts.error(formatDubbingApiError(err));
      } finally {
        busyIds.delete(batchId);
        busyActions.delete(batchId);
      }
    })();
  }

  function handleCancelJob(jobId: string) {
    void runAction(jobId, 'cancel', () => cancelJob(jobId), `Job ${jobId} cancelled.`);
  }

  function handlePauseJob(jobId: string) {
    void runAction(jobId, 'pause', () => pauseJob(jobId), `Job ${jobId} paused.`);
  }

  function handleResumeJob(jobId: string) {
    void runAction(jobId, 'resume', () => resumeJob(jobId), `Job ${jobId} resumed.`);
  }

  function handlePauseBatch(batchId: string) {
    void runAction(batchId, 'pause', () => pauseDubbingBatch(batchId), `Batch ${batchId} paused.`);
  }

  function handleResumeBatch(batchId: string) {
    void runAction(
      batchId,
      'resume',
      () => resumeDubbingBatch(batchId),
      `Batch ${batchId} resumed.`,
    );
  }

  async function handleBulkAction(payload: {
    action: DubbingBulkQueueAction;
    jobIds?: string[];
    batchIds?: string[];
  }) {
    if (bulkBusy) return;
    bulkBusy = true;
    try {
      await bulkQueueAction({
        action: payload.action,
        job_ids: payload.jobIds,
        batch_ids: payload.batchIds,
      });
      const labelMap: Record<DubbingBulkQueueAction, string> = {
        pause: 'Paused selected jobs.',
        resume: 'Resumed selected jobs.',
        approve_recommended: 'Approved selected jobs with recommended fallback.',
        retry: 'Queued selected jobs for retry.',
        cancel: 'Cancelled selected jobs.',
        delete: 'Deleted selected jobs.',
        clean_completed: 'Cleaned completed jobs from queue.',
      };
      toasts.success(labelMap[payload.action]);
      await Promise.allSettled([dubbingStore.refreshBatches(50), dubbingStore.refreshHealth()]);
      if (dubbingStore.selectedDetailJobId) {
        await dubbingStore.refreshSelectedJobDetail();
      }
    } catch (err) {
      toasts.error(formatDubbingApiError(err));
    } finally {
      bulkBusy = false;
    }
  }

  function handleRetryJob(jobId: string, optionsOrEnableAsr?: boolean | RetryDubbingJobRequest) {
    const body: RetryDubbingJobRequest =
      typeof optionsOrEnableAsr === 'boolean'
        ? optionsOrEnableAsr
          ? { from_step: 'transcribing', enable_asr: true }
          : { from_step: 'auto' }
        : (optionsOrEnableAsr ?? { from_step: 'auto' });
    const msg =
      body.from_step === 'publishing'
        ? `Retrying publish for ${jobId} ($0).`
        : body.enable_asr
          ? `Retrying ${jobId} with Whisper ASR.`
          : body.from_step && body.from_step !== 'auto'
            ? `Resuming ${jobId} from ${body.from_step}.`
            : `Retrying ${jobId}.`;
    void runAction(jobId, 'retry', () => retryDubbingJob(jobId, body), msg);
  }

  function handleReconcileTts(jobId: string) {
    void runAction(
      jobId,
      'reconcile',
      () => reconcileDubbingJobTts(jobId, { resume: true, clear_provider_hold: true }),
      `Reconciled TTS holds and resumed ${jobId}.`,
    );
  }

  function handleDeleteJob(jobId: string) {
    void runAction(
      jobId,
      'delete',
      async () => {
        await deleteJob(jobId);
        if (dubbingStore.selectedDetailJobId === jobId) {
          dubbingStore.closeJobInspector();
        }
        if (drawerJobId === jobId) {
          drawerOpen = false;
          drawerJobId = null;
        }
      },
      `Job ${jobId} deleted.`,
    );
  }

  function handleCancelBatch(batchId: string) {
    void runAction(
      batchId,
      'cancel',
      () => cancelDubbingBatch(batchId),
      `Batch ${batchId} cancelled.`,
    );
  }

  function handleDeleteBatch(batchId: string) {
    void runAction(batchId, 'delete', () => deleteBatch(batchId), `Batch ${batchId} deleted.`);
  }

  afterNavigate(({ to }) => {
    if (!to?.url.pathname.startsWith('/dubbing')) return;
    applyDubbingUrlParams(to.url.searchParams);
    if (configured) {
      void syncNow();
      const queryJob = to.url.searchParams.get('job')?.trim();
      if (queryJob && queryJob !== handledQueryJob) {
        handledQueryJob = queryJob;
        openEpisodeDrawer(queryJob);
      }
    }
  });

  onMount(() => {
    applyDubbingUrlParams($page.url.searchParams);
    pageHeader.set({
      kind: 'title',
      icon: 'dubbing',
      title: 'Dubbing',
    });
    void loadMediaPosterIndex().then((idx) => {
      posterIndex = idx;
    });
    ensureRealtimeStatusSync();
    const unmount = dubbingStore.mountManagement();
    void loadAll(true);
    return () => {
      unmount();
    };
  });
</script>

<svelte:head>
  <title>Dubbing - Flasharr</title>
</svelte:head>

<div class="dubbing-shell">
  <DubbingStickyTelemetryBar
    health={dubbingStore.health}
    batches={dubbingStore.batches}
    connectionState={liveSseState}
    onOpenTelemetry={() => (activeSection = 'telemetry')}
  />

  <header class="dp-head">
    <div class="dp-status-cluster">
      <span class="dp-title-icon" aria-hidden="true">
        <AudioLines size={16} />
      </span>
      <div class="dp-title-row">
        <h1>Dubarr</h1>
        <Badge tone={connectionState.tone} size="xs" dot>{connectionState.label}</Badge>
        {#if lastSyncedLabel}
          <span class="dp-synced mono">Synced {lastSyncedLabel}</span>
        {/if}
      </div>
      {#if !loading && configured}
        <div class="dp-counters mono" aria-label="Dubbing queue summary">
          <span>Active: <b class="c-cyan">{queueCounts.active}</b></span>
          <span aria-hidden="true">·</span>
          <span>Waiting: <b class="c-info">{queueCounts.waiting}</b></span>
          <span aria-hidden="true">·</span>
          <span>Action: <b class="c-amber">{queueCounts.paused_action}</b></span>
          <span aria-hidden="true">·</span>
          <span>Done: <b class="cui-ok">{queueCounts.completed}</b></span>
          {#if queueCounts.failed > 0}
            <span aria-hidden="true">·</span>
            <span>Failed: <b class="c-red">{queueCounts.failed}</b></span>
          {/if}
        </div>
      {/if}
    </div>
    <div class="dp-actions">
      {#if configured && !viewerMode && activeSection !== 'settings'}
        <Button
          variant="secondary"
          size="sm"
          onclick={() => (dubbingStore.runtimeSettingsOpen = true)}
        >
          <SlidersHorizontal size={14} aria-hidden="true" /> Runtime settings
        </Button>
      {/if}
      {#if !viewerMode && activeSection !== 'settings'}
        <Button
          variant="ghost"
          size="sm"
          onclick={() => (showConnectionCard = !showConnectionCard)}
        >
          <Settings2 size={14} aria-hidden="true" />
          {showConnectionCard ? 'Hide connection' : 'Connection'}
        </Button>
      {/if}
      <Button
        variant="ghost"
        size="sm"
        loading={refreshing}
        onclick={() => void (configured ? syncNow() : loadAll(false))}
      >
        <RefreshCw size={14} aria-hidden="true" /> Sync
      </Button>
    </div>
  </header>

  <DubbingNavRail
    {activeSection}
    activeCount={queueCounts.active}
    actionCount={queueCounts.paused_action}
    onSelect={(sec) => (activeSection = sec)}
  />

  <div
    id="dubbing-tabpanel"
    class="dubbing-main"
    role="tabpanel"
    aria-labelledby={`dubbing-tab-${activeSection}`}
  >
    {#if dubbingStore.healthError}
      <p class="dp-callout dp-callout--danger" role="alert">{dubbingStore.healthError}</p>
    {/if}

    {#if !loading && !configured}
      <div class="bento-card dp-section dp-setup-callout">
        <div>
          <strong>Dubarr is not integrated yet</strong>
          <p class="dp-sub">
            {#if viewerMode}
              Dubarr integration is not enabled on this server.
            {:else}
              Connect your Dubarr server URL and API key in Settings → Integrations, then return
              here to monitor, configure runtime providers, and control every dubbing job.
            {/if}
          </p>
        </div>
        {#if !viewerMode}
          <Button variant="primary" size="sm" href="/settings?tab=integrations">
            <ExternalLink size={14} aria-hidden="true" /> Open Integrations
          </Button>
        {/if}
      </div>
    {/if}

    {#if !viewerMode && !loading && (showConnectionCard || !configured) && activeSection !== 'settings'}
      <DubbingSettingsCard onSaved={() => void loadAll(false)} />
    {/if}

    {#if !loading && configured}
      {#if activeSection === 'queue'}
        <DubbingQueueTable
          batches={dubbingStore.batches}
          {posterIndex}
          loading={dubbingStore.batchesLoading}
          filter={dubbingStore.filter}
          search={dubbingStore.search}
          expandedBatches={dubbingStore.expandedBatches}
          liveByJobId={dubbingStore.liveByJobId}
          {busyIds}
          {busyActions}
          {bulkBusy}
          readOnly={viewerMode}
          onFilterChange={(f) => (dubbingStore.filter = f)}
          onSearchChange={(q) => (dubbingStore.search = q)}
          onToggleBatch={(id) => dubbingStore.toggleBatchExpanded(id)}
          onExpandAll={() => dubbingStore.expandAllBatches()}
          onCollapseAll={() => dubbingStore.collapseAllBatches()}
          onOpenDetail={openEpisodeDrawer}
          onApproveJob={handleApproveJob}
          onApproveBatch={handleApproveBatch}
          onPauseJob={handlePauseJob}
          onResumeJob={handleResumeJob}
          onPauseBatch={handlePauseBatch}
          onResumeBatch={handleResumeBatch}
          onBulkAction={(p) => void handleBulkAction(p)}
          onReviewCues={openInCueStudio}
          onCancelJob={handleCancelJob}
          onRetryJob={handleRetryJob}
          onReconcileTts={handleReconcileTts}
          onDeleteJob={handleDeleteJob}
          onCancelBatch={handleCancelBatch}
          onDeleteBatch={handleDeleteBatch}
          onReorderBatches={(ids) => void dubbingStore.reorderBatches(ids)}
          onReorderBatchJobs={(bid, ids) => void dubbingStore.reorderBatchJobs(bid, ids)}
        />

        {#if drawerItems.length > 0}
          <section class="dp-drawer-wrap" aria-label="Episode quick inspector drawer">
            <LucianDetailDrawer
              title="Episode Inspector"
              items={drawerItems.slice(0, 12)}
              bind:selectedId={drawerJobId}
              bind:open={drawerOpen}
              onselect={(item) => openEpisodeDrawer(item.id)}
              onclose={() => (drawerOpen = false)}
            >
              {#snippet detail(item)}
                {@const job = allNormalizedJobs.find((j) => j.jobId === item.id)}
                {@const logs = dubbingStore.activityLogByJobId[item.id] ?? []}
                {#if job}
                  {@const chunks = buildPhaseChunks(job)}
                  <div class="dp-drawer-body">
                    <div class="dp-drawer-head">
                      <strong class="dp-drawer-title">{job.label}</strong>
                      <Badge tone={statusBadgeTone(job.status)} size="xs" mono>
                        {formatStageLabel(job.status)}
                      </Badge>
                    </div>
                    <p class="dp-drawer-path mono">{job.sourcePath || job.jobId}</p>

                    {#if job.degradations.length > 0}
                      <DubbingDegradationsPills degradations={job.degradations} />
                    {/if}

                    <div class="dp-drawer-phases" aria-label="8-segment phase progress">
                      {#each chunks as ch (ch.code)}
                        <span
                          class="dp-drawer-chip"
                          data-state={ch.state}
                          title={`${ch.label}: ${ch.state}`}
                        >
                          {ch.code}
                        </span>
                      {/each}
                    </div>

                    <div class="dp-drawer-actions">
                      <Button
                        variant="primary"
                        size="sm"
                        onclick={() => openInCueStudio(job.jobId)}
                      >
                        <AudioWaveform size={13} aria-hidden="true" /> Open in Cue Studio
                      </Button>
                      {#if !viewerMode && job.actions.canApprove}
                        <Button
                          variant="secondary"
                          size="sm"
                          onclick={() => handleApproveJob(job.jobId)}
                        >
                          <Sparkles size={13} aria-hidden="true" /> Approve
                        </Button>
                      {/if}
                      {#if !viewerMode && job.actions.canPause}
                        <Button variant="ghost" size="sm" onclick={() => handlePauseJob(job.jobId)}>
                          <Pause size={13} aria-hidden="true" /> Pause
                        </Button>
                      {:else if !viewerMode && job.actions.canResume}
                        <Button
                          variant="ghost"
                          size="sm"
                          onclick={() => handleResumeJob(job.jobId)}
                        >
                          <Play size={13} aria-hidden="true" /> Resume
                        </Button>
                      {/if}
                      {#if !viewerMode && job.actions.canRetry}
                        <Button variant="ghost" size="sm" onclick={() => handleRetryJob(job.jobId)}>
                          <RotateCcw size={13} aria-hidden="true" /> Retry
                        </Button>
                      {/if}
                      {#if !viewerMode && job.actions.canCancel}
                        <Button
                          variant="ghost"
                          size="sm"
                          onclick={() => handleCancelJob(job.jobId)}
                        >
                          <XCircle size={13} aria-hidden="true" /> Cancel
                        </Button>
                      {/if}
                      {#if !viewerMode && job.actions.canDelete}
                        <Button
                          variant="ghost"
                          size="sm"
                          onclick={() => handleDeleteJob(job.jobId)}
                        >
                          <Trash2 size={13} aria-hidden="true" /> Delete
                        </Button>
                      {/if}
                    </div>

                    <div class="dp-drawer-logs">
                      <small>Recent activity ({logs.length})</small>
                      {#if logs.length === 0}
                        <p class="dp-muted">No live log entries yet for this episode.</p>
                      {:else}
                        <ul>
                          {#each logs.slice(-8) as entry, idx (idx)}
                            <li>
                              <span class="mono dp-log-step">{entry.stage ?? 'log'}</span>
                              <span>{entry.message ?? '—'}</span>
                            </li>
                          {/each}
                        </ul>
                      {/if}
                    </div>
                  </div>
                {/if}
              {/snippet}
            </LucianDetailDrawer>
          </section>
        {/if}
      {:else if activeSection === 'cue-studio'}
        <DubbingCueStudio
          batches={dubbingStore.batches}
          initialJobId={cueStudioJobId}
          onChanged={() => void syncNow()}
        />
      {:else if activeSection === 'voices'}
        <DubbingVoicesBiblePanel
          scopeKey={deepLinkScope}
          initialTitle={deepLinkTitle}
          backHref={deepLinkFrom}
          readOnly={viewerMode}
          onSelectScope={(nextScope, nextTitle) => {
            deepLinkScope = nextScope;
            if (nextTitle) deepLinkTitle = nextTitle;
          }}
          onOpenSettings={viewerMode ? undefined : () => (dubbingStore.runtimeSettingsOpen = true)}
        />
      {:else if activeSection === 'telemetry'}
        <DubbingTelemetryStrip
          health={dubbingStore.health}
          onOpenSettings={viewerMode ? undefined : () => (dubbingStore.runtimeSettingsOpen = true)}
        />
      {:else if activeSection === 'settings'}
        <section class="bento-card dp-section dp-settings-panel" aria-label="Dubarr settings">
          <div class="dp-section-head">
            <div>
              <h2>Dubarr connection &amp; runtime</h2>
              <p class="dp-sub">
                Configure the Dubarr server URL, API credentials, voice providers, and pipeline
                defaults.
              </p>
            </div>
            {#if !viewerMode}
              <Button
                variant="secondary"
                size="sm"
                onclick={() => (dubbingStore.runtimeSettingsOpen = true)}
              >
                <SlidersHorizontal size={14} aria-hidden="true" /> Runtime settings
              </Button>
            {/if}
          </div>
          {#if !viewerMode}
            <DubbingSettingsCard onSaved={() => void loadAll(false)} />
          {/if}
        </section>
      {/if}
    {/if}
  </div>
</div>

{#if !viewerMode}
  <DubbingRuntimeSettingsModal
    open={dubbingStore.runtimeSettingsOpen}
    onClose={() => (dubbingStore.runtimeSettingsOpen = false)}
    onSaved={() => {
      void dubbingStore.refreshHealth();
      void dubbingStore.refreshBatches(50);
    }}
  />
{/if}

<style>
  .dubbing-shell {
    display: flex;
    flex-direction: column;
    gap: 12px;
    width: min(100%, 1680px);
    min-height: 0;
    box-sizing: border-box;
    margin: 0 auto;
    padding: 12px var(--cui-screen-margin) var(--cui-space-xl);
  }

  .dubbing-main {
    width: 100%;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-md);
  }

  .dp-head {
    flex: none;
    display: flex;
    flex-wrap: nowrap;
    align-items: center;
    justify-content: space-between;
    gap: 8px 12px;
    padding: 2px 0 8px;
    border-bottom: 1px solid color-mix(in srgb, var(--cui-line) 75%, transparent);
  }

  .dp-status-cluster {
    display: flex;
    align-items: center;
    flex-wrap: nowrap;
    gap: 8px;
    min-width: 0;
    flex: 1 1 auto;
    overflow: hidden;
  }

  .dp-title-icon {
    flex: none;
    width: 30px;
    height: 30px;
    border-radius: 0;
    clip-path: var(--cui-chamfer-sm);
    display: grid;
    place-items: center;
    background: var(--cui-tone-primary-bg);
    border: 1px solid var(--cui-tone-primary-border);
    color: var(--cui-primary);
  }

  .dp-title-row {
    display: flex;
    align-items: center;
    gap: var(--cui-space-xs);
    flex-wrap: wrap;
  }

  .dp-title-row h1 {
    margin: 0;
    font-family: var(--cui-font-heading);
    font-size: var(--cui-text-md);
    font-weight: 800;
    line-height: 1.15;
    color: var(--cui-text-primary);
  }

  .dp-synced {
    font-size: var(--cui-text-xs);
    font-variant-numeric: tabular-nums;
    color: var(--cui-text-tertiary);
  }

  .dp-counters {
    display: inline-flex;
    align-items: center;
    flex-wrap: nowrap;
    gap: 6px;
    padding: 3px 10px;
    font-size: 0.7rem;
    white-space: nowrap;
    color: var(--cui-text-secondary);
    background: color-mix(in srgb, var(--cui-surface-2) 72%, transparent);
    border: 1px solid color-mix(in srgb, var(--cui-line) 80%, transparent);
    border-radius: var(--cui-radius-md, 6px);
  }

  .dp-counters b {
    font-weight: 700;
  }

  .c-cyan {
    color: var(--cui-primary);
  }

  .c-info {
    color: var(--cui-info);
  }

  .c-amber {
    color: var(--cui-warning);
  }

  .cui-ok {
    color: var(--cui-success);
  }

  .c-red {
    color: var(--cui-danger);
  }

  .dp-sub {
    margin: 2px 0 0;
    max-width: none;
    font-size: var(--cui-text-xs);
    line-height: 1.4;
    color: var(--cui-text-secondary);
  }

  .dp-actions {
    flex: none;
    display: flex;
    flex-wrap: nowrap;
    align-items: center;
    gap: 6px;
  }

  .dp-setup-callout {
    flex: none;
    flex-direction: row;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--cui-space-sm);
  }

  .dp-callout {
    flex: none;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--cui-space-sm);
    margin: 0;
    padding: var(--cui-space-xs) var(--cui-space-sm);
    border-radius: 0;
    clip-path: var(--cui-chamfer-xs);
    font-size: var(--cui-text-xs);
  }

  .dp-callout--danger {
    border: 1px solid var(--cui-tone-danger-border);
    background: var(--cui-tone-danger-bg);
    color: var(--cui-tone-danger-fg);
  }

  .dp-drawer-wrap {
    margin-top: 4px;
  }

  .dp-drawer-body {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .dp-drawer-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }

  .dp-drawer-title {
    font-size: 0.9rem;
    color: var(--cui-text-primary);
  }

  .dp-drawer-path {
    margin: 0;
    font-size: 0.7rem;
    color: var(--cui-text-tertiary);
    word-break: break-all;
  }

  .dp-drawer-phases {
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    gap: 4px;
  }

  .dp-drawer-chip {
    padding: 3px 6px;
    text-align: center;
    font-family: var(--cui-font-mono);
    font-size: 0.65rem;
    font-weight: 700;
    border: 1px solid var(--cui-line);
    color: var(--cui-text-tertiary);
    background: color-mix(in srgb, var(--cui-surface-0) 60%, transparent);
  }

  .dp-drawer-chip[data-state='done'] {
    border-color: color-mix(in srgb, var(--cui-success) 50%, transparent);
    color: var(--cui-success);
  }

  .dp-drawer-chip[data-state='active'] {
    border-color: var(--cui-primary);
    color: var(--cui-primary);
  }

  .dp-drawer-chip[data-state='waiting'] {
    border-color: color-mix(in srgb, var(--cui-info) 50%, transparent);
    color: var(--cui-info);
  }

  .dp-drawer-chip[data-state='paused'] {
    border-color: color-mix(in srgb, var(--cui-warning) 50%, transparent);
    color: var(--cui-warning);
  }

  .dp-drawer-chip[data-state='error'] {
    border-color: color-mix(in srgb, var(--cui-danger) 50%, transparent);
    color: var(--cui-danger);
  }

  .dp-drawer-actions {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }

  .dp-drawer-logs small {
    display: block;
    font-size: 0.72rem;
    font-weight: 600;
    color: var(--cui-text-secondary);
    margin-bottom: 6px;
  }

  .dp-drawer-logs ul {
    margin: 0;
    padding: 0;
    list-style: none;
    display: flex;
    flex-direction: column;
    gap: 4px;
    font-size: 0.72rem;
    color: var(--cui-text-secondary);
  }

  .dp-drawer-logs li {
    display: flex;
    gap: 6px;
  }

  .dp-log-step {
    color: var(--cui-primary);
    flex: none;
  }

  .dp-section-head {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
  }

  .dp-section-head h2 {
    margin: 0;
    font-family: var(--cui-font-heading);
    font-size: 1.05rem;
    font-weight: 700;
    color: var(--cui-text-primary);
  }

  .dp-settings-panel :global(.cui-button),
  .dp-settings-panel :global(button) {
    text-transform: none;
    letter-spacing: 0.01em;
  }

  .dp-section-title {
    display: flex;
    align-items: center;
    gap: 10px;
  }

  .dp-section-title h2 {
    margin: 0;
    font-size: 0.95rem;
    font-weight: 800;
  }

  .dp-bible-grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(220px, 1fr));
    gap: 10px;
  }

  .dp-bible-card {
    padding: 12px;
    border: 1px solid var(--cui-line);
    background: color-mix(in srgb, var(--cui-surface-2) 72%, transparent);
    clip-path: var(--cui-chamfer-xs);
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .dp-bible-card strong {
    font-size: 0.85rem;
    color: var(--cui-text-primary);
  }

  .dp-bible-meta {
    display: flex;
    gap: 6px;
    font-size: 0.7rem;
    color: var(--cui-text-tertiary);
  }

  .dp-muted {
    margin: 0;
    font-size: 0.78rem;
    color: var(--cui-text-tertiary);
  }

  :global(.dp-section) {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-md);
    padding: var(--cui-space-md) var(--cui-space-lg);
  }

  .mono {
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
  }

  @media (max-width: 1180px) {
    .dp-head,
    .dp-status-cluster,
    .dp-actions {
      flex-wrap: wrap;
    }
  }

  @media (max-width: 900px) {
    .dubbing-shell {
      flex-direction: column;
      padding: var(--cui-space-sm);
      padding-bottom: calc(
        var(--cui-mobile-bottom-nav-height, 64px) + var(--cui-mobile-safe-area-bottom, 0px) +
          var(--cui-space-lg)
      );
    }
  }
</style>
