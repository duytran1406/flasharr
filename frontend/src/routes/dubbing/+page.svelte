<script lang="ts">
  import { AudioLines, ExternalLink, RefreshCw, Settings2, SlidersHorizontal } from 'lucide-svelte';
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
    formatBatchApproveToast,
  } from '$lib/components/dubbing/dubbingManagementHelpers';
  import DubbingQueueTable from '$lib/components/dubbing/DubbingQueueTable.svelte';
  import DubbingRuntimeSettingsModal from '$lib/components/dubbing/DubbingRuntimeSettingsModal.svelte';
  import DubbingTelemetryStrip from '$lib/components/dubbing/DubbingTelemetryStrip.svelte';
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

  type BusyActionKind = 'approve' | 'pause' | 'resume' | 'retry' | 'reconcile' | 'cancel' | 'delete';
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

  const queueCounts = $derived(
    buildDubbingQueueRows(dubbingStore.batches, 'all', '', dubbingStore.liveByJobId).counts,
  );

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
            void dubbingStore.openJobInspector(queryJob);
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
          void dubbingStore.openJobInspector(queryJob);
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
    void runAction(jobId, 'approve', () => approveJob(jobId, req), `Job ${jobId} approved (${label}).`);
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
    void runAction(batchId, 'resume', () => resumeDubbingBatch(batchId), `Batch ${batchId} resumed.`);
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
      },
      `Job ${jobId} deleted.`,
    );
  }

  function handleCancelBatch(batchId: string) {
    void runAction(batchId, 'cancel', () => cancelDubbingBatch(batchId), `Batch ${batchId} cancelled.`);
  }

  function handleDeleteBatch(batchId: string) {
    void runAction(batchId, 'delete', () => deleteBatch(batchId), `Batch ${batchId} deleted.`);
  }

  afterNavigate(({ to }) => {
    if (!to?.url.pathname.startsWith('/dubbing')) return;
    if (configured) {
      void syncNow();
      const queryJob = to.url.searchParams.get('job')?.trim();
      if (queryJob && queryJob !== handledQueryJob) {
        handledQueryJob = queryJob;
        void dubbingStore.openJobInspector(queryJob);
      }
    }
  });

  onMount(() => {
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

<div class="dubbing-page">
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
      {#if configured && !viewerMode}
        <Button
          variant="secondary"
          size="sm"
          onclick={() => (dubbingStore.runtimeSettingsOpen = true)}
        >
          <SlidersHorizontal size={15} aria-hidden="true" /> Dubarr Settings
        </Button>
      {/if}
      {#if !viewerMode}
        <Button variant="ghost" size="sm" onclick={() => (showConnectionCard = !showConnectionCard)}>
          <Settings2 size={15} aria-hidden="true" />
          {showConnectionCard ? 'Hide Connection' : 'Connection'}
        </Button>
      {/if}
      <Button
        variant="ghost"
        size="sm"
        loading={refreshing}
        onclick={() => void (configured ? syncNow() : loadAll(false))}
      >
        <RefreshCw size={15} aria-hidden="true" /> Sync
      </Button>
    </div>
  </header>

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
            Connect your Dubarr server URL and API key in Settings → Integrations, then return here to
            monitor, configure runtime providers, and control every dubbing job.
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

  {#if !viewerMode && !loading && (showConnectionCard || !configured)}
    <DubbingSettingsCard onSaved={() => void loadAll(false)} />
  {/if}

  {#if !loading && configured}
    <DubbingTelemetryStrip
      health={dubbingStore.health}
      onOpenSettings={viewerMode ? undefined : () => (dubbingStore.runtimeSettingsOpen = true)}
    />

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
      onOpenDetail={(jobId) => void dubbingStore.openJobInspector(jobId)}
      onApproveJob={handleApproveJob}
      onApproveBatch={handleApproveBatch}
      onPauseJob={handlePauseJob}
      onResumeJob={handleResumeJob}
      onPauseBatch={handlePauseBatch}
      onResumeBatch={handleResumeBatch}
      onBulkAction={(p) => void handleBulkAction(p)}
      onReviewCues={(jobId) => dubbingStore.openCueReview(jobId)}
      onCancelJob={handleCancelJob}
      onRetryJob={handleRetryJob}
      onReconcileTts={handleReconcileTts}
      onDeleteJob={handleDeleteJob}
      onCancelBatch={handleCancelBatch}
      onDeleteBatch={handleDeleteBatch}
    />
  {/if}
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
  .dubbing-page {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-md);
    width: min(100%, 1440px);
    height: auto;
    min-height: 0;
    box-sizing: border-box;
    margin: 0 auto;
    padding: var(--cui-space-md) var(--cui-screen-margin) var(--cui-space-xl);
    overflow: visible;
  }

  .dp-head {
    flex: none;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--cui-space-sm) var(--cui-space-md);
    padding-bottom: var(--cui-space-xs);
    border-bottom: 1px solid var(--cui-line);
  }

  .dp-status-cluster {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: var(--cui-space-sm);
    min-width: 0;
    flex: 1 1 320px;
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
    flex-wrap: wrap;
    gap: 6px;
    padding: 3px 10px;
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
    background: color-mix(in srgb, var(--cui-surface-2) 88%, transparent);
    border: 1px solid var(--cui-line);
    clip-path: var(--cui-chamfer-xs);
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

  .c-green,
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
    flex-wrap: wrap;
    align-items: center;
    gap: var(--cui-space-xs);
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

  @media (max-width: 767px) {
    .dubbing-page {
      padding: var(--cui-space-sm);
      padding-bottom: calc(
        var(--cui-mobile-bottom-nav-height, 64px) + var(--cui-mobile-safe-area-bottom, 0px) +
          var(--cui-space-lg)
      );
    }
  }
</style>
